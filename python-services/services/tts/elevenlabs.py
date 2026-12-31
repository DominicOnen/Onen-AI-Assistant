import asyncio
import httpx
import structlog

from services.config import settings

logger = structlog.get_logger()


class ElevenLabsTTSService:
    def __init__(self, settings):
        self.settings = settings
        self.api_key = settings.elevenlabs_api_key
        self.voice_id = settings.elevenlabs_voice_id
        self.model = settings.elevenlabs_model
        self.client = None

    async def _get_client(self):
        if self.client is None:
            self.client = httpx.AsyncClient(
                base_url="https://api.elevenlabs.io/v1",
                headers={
                    "xi-api-key": self.api_key,
                    "Content-Type": "application/json",
                },
                timeout=30.0,
            )
        return self.client

    async def synthesize(self, text: str, voice_id: str = None, speed: float = 1.0, stream: bool = False) -> bytes:
        if not self.api_key:
            logger.warning("ElevenLabs API key not set")
            return b""

        voice = voice_id or self.voice_id

        try:
            client = await self._get_client()

            payload = {
                "text": text,
                "model_id": self.model,
                "voice_settings": {
                    "stability": 0.5,
                    "similarity_boost": 0.75,
                    "style": 0.0,
                    "use_speaker_boost": True,
                    "speed": speed,
                },
            }

            if stream:
                return await self._synthesize_stream(client, voice, payload)
            else:
                return await self._synthesize_once(client, voice, payload)

        except Exception as e:
            logger.error("ElevenLabs synthesis failed", error=str(e))
            return b""

    async def _synthesize_once(self, client: httpx.AsyncClient, voice_id: str, payload: dict) -> bytes:
        response = await client.post(
            f"/text-to-speech/{voice_id}",
            json=payload,
            headers={"Accept": "audio/mpeg"},
        )
        response.raise_for_status()
        return response.content

    async def _synthesize_stream(self, client: httpx.AsyncClient, voice_id: str, payload: dict) -> bytes:
        async with client.stream(
            "POST",
            f"/text-to-speech/{voice_id}/stream",
            json=payload,
            headers={"Accept": "audio/mpeg"},
        ) as response:
            response.raise_for_status()
            chunks = []
            async for chunk in response.aiter_bytes():
                chunks.append(chunk)
            return b"".join(chunks)

    async def close(self):
        if self.client:
            await self.client.aclose()