import os
from pathlib import Path
from typing import Optional
from pydantic_settings import BaseSettings
from pydantic import Field


class Settings(BaseSettings):
    host: str = "0.0.0.0"
    http_port: int = 8000
    grpc_port: int = 50051

    # STT
    stt_provider: str = "faster-whisper"
    whisper_model: str = "base"
    whisper_device: str = "cpu"
    whisper_compute_type: str = "int8"
    deepgram_api_key: Optional[str] = None

    # LLM
    llm_provider: str = "openai"
    openai_api_key: Optional[str] = None
    openai_model: str = "gpt-4o-mini"
    openai_base_url: str = "https://api.openai.com/v1"

    local_llm_provider: str = "ollama"
    ollama_host: str = "http://localhost:11434"
    ollama_model: str = "deepseek-coder:6b"
    local_model: str = "deepseek-coder:6b"

    router_threshold: float = 0.7

    # TTS
    tts_provider: str = "elevenlabs"
    elevenlabs_api_key: Optional[str] = None
    elevenlabs_voice_id: str = "21m00Tcm4TlvDq8ikWAM"
    elevenlabs_model: str = "eleven_flash_v2_5"

    piper_voice: str = "en_US-lessac-medium"
    piper_path: str = "piper"

    # Smart Home
    ha_url: str = "http://homeassistant.local:8123"
    ha_token: Optional[str] = None

    # Learning
    learning_enabled: bool = True
    learning_db_path: str = "~/.onen/learning.db"

    # Vector Store
    chroma_db_path: str = "~/.onen/chroma"
    embedding_model: str = "all-MiniLM-L6-v2"

    # Skills
    workspaces: list[str] = Field(default_factory=list)

    class Config:
        env_file = ".env"
        env_file_encoding = "utf-8"
        extra = "ignore"


settings = Settings()