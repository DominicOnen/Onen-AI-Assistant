import asyncio
import subprocess
import structlog
import tempfile
import os

from services.config import settings

logger = structlog.get_logger()


class PiperTTSService:
    def __init__(self, settings):
        self.settings = settings
        self.voice = settings.piper_voice
        self.piper_path = settings.piper_path

    async def synthesize(self, text: str, voice_id: str = None, speed: float = 1.0, stream: bool = False) -> bytes:
        voice = voice_id or self.voice

        try:
            with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as tmp:
                tmp_path = tmp.name

            cmd = [
                self.piper_path,
                "--model", voice,
                "--output_file", tmp_path,
                "--length_scale", str(1.0 / speed),
            ]

            process = await asyncio.create_subprocess_exec(
                *cmd,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )

            stdout, stderr = await process.communicate(input=text.encode())

            if process.returncode != 0:
                logger.error("Piper synthesis failed", stderr=stderr.decode())
                return b""

            with open(tmp_path, "rb") as f:
                audio_data = f.read()

            os.unlink(tmp_path)

            logger.debug("Piper synthesis completed", size=len(audio_data))
            return audio_data

        except FileNotFoundError:
            logger.error("Piper not found. Install from https://github.com/rhasspy/piper")
            return b""
        except Exception as e:
            logger.error("Piper synthesis failed", error=str(e))
            return b""