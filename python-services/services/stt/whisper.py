import asyncio
import io
import numpy as np
import structlog
from faster_whisper import WhisperModel

from services.config import settings

logger = structlog.get_logger()


class WhisperSTTService:
    def __init__(self, settings):
        self.settings = settings
        self.model = None
        self._load_model()

    def _load_model(self):
        logger.info("Loading faster-whisper model", model=self.settings.whisper_model)
        self.model = WhisperModel(
            self.settings.whisper_model,
            device=self.settings.whisper_device,
            compute_type=self.settings.whisper_compute_type,
        )
        logger.info("Whisper model loaded")

    async def transcribe_chunk(self, audio_data: bytes, sample_rate: int, stream: bool = False) -> str:
        loop = asyncio.get_event_loop()
        return await loop.run_in_executor(None, self._transcribe_sync, audio_data, sample_rate, stream)

    def _transcribe_sync(self, audio_data: bytes, sample_rate: int, stream: bool) -> str:
        try:
            audio_np = np.frombuffer(audio_data, dtype=np.int16).astype(np.float32) / 32768.0

            if sample_rate != 16000:
                import torchaudio.transforms as T
                import torch
                resampler = T.Resample(sample_rate, 16000)
                audio_tensor = torch.from_numpy(audio_np).unsqueeze(0)
                audio_np = resampler(audio_tensor).squeeze(0).numpy()

            segments, info = self.model.transcribe(
                audio_np,
                language="en",
                beam_size=5,
                vad_filter=True,
                vad_parameters=dict(min_silence_duration_ms=500),
            )

            text = " ".join([segment.text for segment in segments])
            logger.debug("Transcription completed", text=text[:100], language=info.language)
            return text.strip()

        except Exception as e:
            logger.error("Transcription failed", error=str(e))
            return ""