import asyncio
import httpx
import structlog

from services.config import settings

logger = structlog.get_logger()


class DeepgramSTTService:
    def __init__(self, settings):
        self.settings = settings
        self.api_key = settings.deepgram_api_key
        self.client = None

    async def _get_client(self):
        if self.client is None:
            self.client = httpx.AsyncClient(
                base_url="https://api.deepgram.com/v1",
                headers={"Authorization": f"Token {self.api_key}"},
                timeout=30.0,
            )
        return self.client

    async def transcribe_chunk(self, audio_data: bytes, sample_rate: int, stream: bool = False) -> str:
        if not self.api_key:
            logger.warning("Deepgram API key not set")
            return ""

        try:
            client = await self._get_client()
            
            params = {
                "model": "nova-2",
                "language": "en",
                "smart_format": "true",
                "punctuate": "true",
                "utterances": "true",
            }
            if stream:
                params["interim_results"] = "true"

            response = await client.post(
                "/listen",
                params=params,
                content=audio_data,
                headers={"Content-Type": "audio/raw"},
            )
            response.raise_for_status()

            result = response.json()
            transcript = result.get("results", {}).get("channels", [{}])[0].get("alternatives", [{}])[0].get("transcript", "")
            
            logger.debug("Deepgram transcription completed", text=transcript[:100])
            return transcript.strip()

        except Exception as e:
            logger.error("Deepgram transcription failed", error=str(e))
            return ""

    async def close(self):
        if self.client:
            await self.client.aclose()