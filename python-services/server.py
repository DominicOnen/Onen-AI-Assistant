import asyncio
import json
import logging
import os
import sys
from contextlib import asynccontextmanager
from pathlib import Path

import grpc
import structlog
from fastapi import FastAPI
from fastapi.middleware.cors import CORSMiddleware

from services.config import Settings
from services.stt.whisper import WhisperSTTService
from services.tts.elevenlabs import ElevenLabsTTSService
from services.llm.agent import LLMAgent
from services.skills.registry import SkillRegistry
from services.learning.pattern_extractor import PatternExtractor
from services.memory.vector_store import VectorStore

sys.path.insert(0, str(Path(__file__).parent / "proto"))

import onen_pb2 as pb2
import onen_pb2_grpc as pb2_grpc

structlog.configure(
    processors=[
        structlog.stdlib.filter_by_level,
        structlog.stdlib.add_logger_name,
        structlog.stdlib.add_log_level,
        structlog.stdlib.PositionalArgumentsFormatter(),
        structlog.processors.TimeStamper(fmt="iso"),
        structlog.processors.StackInfoRenderer(),
        structlog.processors.format_exc_info,
        structlog.processors.UnicodeDecoder(),
        structlog.processors.JSONRenderer(),
    ],
    context_class=dict,
    logger_factory=structlog.stdlib.LoggerFactory(),
    wrapper_class=structlog.stdlib.BoundLogger,
    cache_logger_on_first_use=True,
)

logging.basicConfig(
    format="%(message)s",
    stream=sys.stdout,
    level=logging.INFO,
)

logger = structlog.get_logger()


class AudioServicer(pb2_grpc.AudioServiceServicer):
    async def StreamAudio(self, request_iterator, context):
        async for chunk in request_iterator:
            yield pb2.AudioChunk(data=b"", sample_rate=16000, channels=1, timestamp_ms=0, is_final=False)

    async def GetConfig(self, request, context):
        return pb2.AudioConfig(
            input_sample_rate=16000,
            output_sample_rate=24000,
            input_channels=1,
            output_channels=2,
            input_device="default",
            output_device="default",
        )

    async def SetConfig(self, request, context):
        return pb2.AudioConfig()


class STTServicer(pb2_grpc.STTServiceServicer):
    def __init__(self, settings: Settings):
        self.stt_service = WhisperSTTService(settings)

    async def Transcribe(self, request_iterator, context):
        async for request in request_iterator:
            if request.audio:
                text = await self.stt_service.transcribe_chunk(
                    request.audio.data,
                    request.audio.sample_rate,
                    request.stream
                )
                yield pb2.STTResponse(
                    text=text,
                    confidence=0.9,
                    is_final=not request.stream,
                    latency_ms=100,
                )

    async def TranscribeOnce(self, request, context):
        if request.audio:
            text = await self.stt_service.transcribe_chunk(
                request.audio.data,
                request.audio.sample_rate,
                False
            )
            return pb2.STTResponse(
                text=text,
                confidence=0.9,
                is_final=True,
                latency_ms=100,
            )
        return pb2.STTResponse(text="", confidence=0.0, is_final=True, latency_ms=0)


class TTSServicer(pb2_grpc.TTSServiceServicer):
    def __init__(self, settings: Settings):
        self.tts_service = ElevenLabsTTSService(settings)

    async def Synthesize(self, request, context):
        audio_data = await self.tts_service.synthesize(
            request.text,
            request.voice_id,
            request.speed,
            request.stream
        )

        chunk_size = 4096
        for i in range(0, len(audio_data), chunk_size):
            chunk = audio_data[i:i+chunk_size]
            yield pb2.TTSResponse(
                audio=chunk,
                sample_rate=24000,
                is_final=(i + chunk_size >= len(audio_data)),
                latency_ms=50,
            )

    async def SynthesizeOnce(self, request, context):
        audio_data = await self.tts_service.synthesize(
            request.text,
            request.voice_id,
            request.speed,
            False
        )
        return pb2.TTSResponse(
            audio=audio_data,
            sample_rate=24000,
            is_final=True,
            latency_ms=50,
        )


class LLMServicer(pb2_grpc.LLMServiceServicer):
    def __init__(self, settings: Settings):
        self.llm_agent = LLMAgent(settings)

    async def Chat(self, request_iterator, context):
        async for request in request_iterator:
            response = await self.llm_agent.chat(
                request.user_message,
                [{"role": m.role, "content": m.content} for m in request.history],
                request.available_tools,
                request.system_prompt,
                request.temperature,
                request.max_tokens,
                request.stream
            )
            yield pb2.LLMResponse(
                content=response.get("content", ""),
                tool_calls=response.get("tool_calls", []),
                done=response.get("done", True),
                latency_ms=response.get("latency_ms", 0),
            )

    async def ChatOnce(self, request, context):
        response = await self.llm_agent.chat(
            request.user_message,
            [{"role": m.role, "content": m.content} for m in request.history],
            request.available_tools,
            request.system_prompt,
            request.temperature,
            request.max_tokens,
            False
        )
        return pb2.LLMResponse(
            content=response.get("content", ""),
            tool_calls=response.get("tool_calls", []),
            done=response.get("done", True),
            latency_ms=response.get("latency_ms", 0),
        )


class SkillServicer(pb2_grpc.SkillServiceServicer):
    def __init__(self, settings: Settings):
        self.skill_registry = SkillRegistry(settings)

    async def ListSkills(self, request, context):
        skills = await self.skill_registry.list_skills()
        for skill in skills:
            yield pb2.SkillSchema(
                name=skill.name,
                description=skill.description,
                tools=[
                    pb2.ToolSchema(name=t.name, description=t.description, parameters=t.parameters)
                    for t in skill.tools
                ]
            )

    async def Execute(self, request, context):
        args_json = json.dumps(dict(request.arguments)) if request.arguments else "{}"
        result = await self.skill_registry.execute(
            request.skill,
            request.tool,
            args_json,
            {}
        )
        return pb2.SkillResponse(
            result=result.get("result", ""),
            error=result.get("error", False),
            error_message=result.get("error_message", ""),
            latency_ms=result.get("latency_ms", 0),
        )


class LearningServicer(pb2_grpc.LearningServiceServicer):
    def __init__(self, settings: Settings):
        self.pattern_extractor = PatternExtractor(settings)

    async def RecordEvent(self, request, context):
        await self.pattern_extractor.record_event(
            request.source,
            request.event_type,
            request.payload,
            request.timestamp_ms,
            request.project_hash
        )
        return pb2.Empty()

    async def GetProfile(self, request, context):
        return pb2.LearningProfile(
            profile_type=request.profile_type,
            key=request.key,
            value="{}",
            confidence=1.0,
            updated_at=0,
        )

    async def GetSuggestion(self, request, context):
        suggestion = await self.pattern_extractor.get_suggestion(request.context, request.trigger)
        return pb2.SuggestionResponse(
            suggestion=suggestion.suggestion,
            type=suggestion.type_,
            confidence=suggestion.confidence,
            reasoning=suggestion.reasoning,
            metadata=suggestion.metadata,
        )


class SystemServicer(pb2_grpc.SystemServiceServicer):
    async def Execute(self, request, context):
        return pb2.SystemResponse(
            result="{}",
            error=False,
            error_message="",
        )


class HealthServicer(pb2_grpc.HealthServiceServicer):
    async def Check(self, request, context):
        return pb2.HealthResponse(
            status=pb2.HealthResponse.Status.SERVING,
            details={"version": "0.1.0"},
            uptime_ms=0,
        )


@asynccontextmanager
async def lifespan(app: FastAPI):
    settings = Settings()

    server = grpc.aio.server()

    pb2_grpc.add_AudioServiceServicer_to_server(AudioServicer(), server)
    pb2_grpc.add_STTServiceServicer_to_server(STTServicer(settings), server)
    pb2_grpc.add_TTSServiceServicer_to_server(TTSServicer(settings), server)
    pb2_grpc.add_LLMServiceServicer_to_server(LLMServicer(settings), server)
    pb2_grpc.add_SkillServiceServicer_to_server(SkillServicer(settings), server)
    pb2_grpc.add_LearningServiceServicer_to_server(LearningServicer(settings), server)
    pb2_grpc.add_SystemServiceServicer_to_server(SystemServicer(), server)
    pb2_grpc.add_HealthServiceServicer_to_server(HealthServicer(), server)

    listen_addr = f"[::]:{settings.grpc_port}"
    server.add_insecure_port(listen_addr)

    logger.info("Starting gRPC server", port=settings.grpc_port)
    await server.start()

    yield

    logger.info("Shutting down gRPC server")
    await server.stop(5)


def create_app() -> FastAPI:
    settings = Settings()

    app = FastAPI(
        title="Onen Services",
        version="0.1.0",
        lifespan=lifespan,
    )

    app.add_middleware(
        CORSMiddleware,
        allow_origins=["*"],
        allow_credentials=True,
        allow_methods=["*"],
        allow_headers=["*"],
    )

    @app.get("/health")
    async def health():
        return {"status": "healthy", "version": "0.1.0"}

    return app


if __name__ == "__main__":
    import uvicorn
    settings = Settings()
    uvicorn.run(
        "server:create_app",
        factory=True,
        host=settings.host,
        port=settings.http_port,
        log_level="info",
    )