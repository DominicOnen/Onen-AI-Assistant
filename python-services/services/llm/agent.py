import asyncio
import json
import structlog
from typing import Optional

from services.config import settings
from .openai_client import OpenAIClient
from .ollama_client import OllamaClient

logger = structlog.get_logger()


class LLMAgent:
    def __init__(self, settings):
        self.settings = settings
        self.openai_client = OpenAIClient(settings)
        self.ollama_client = OllamaClient(settings)
        self.router_threshold = settings.router_threshold

    def estimate_complexity(self, message: str, history: list) -> float:
        complexity = 0.0

        if len(message) > 500:
            complexity += 0.3
        if len(message) > 2000:
            complexity += 0.2

        code_keywords = ["function", "class", "def ", "async", "await", "import", "from ", "return", "if __name__"]
        if any(kw in message.lower() for kw in code_keywords):
            complexity += 0.3

        arch_keywords = ["architecture", "design", "pattern", "refactor", "optimize", "scale", "database"]
        if any(kw in message.lower() for kw in arch_keywords):
            complexity += 0.4

        debug_keywords = ["error", "bug", "debug", "traceback", "exception", "crash", "fail"]
        if any(kw in message.lower() for kw in debug_keywords):
            complexity += 0.2

        if len(history) > 10:
            complexity += 0.2

        return min(complexity, 1.0)

    async def chat(
        self,
        message: str,
        history: list,
        tools: list,
        system_prompt: str,
        temperature: float,
        max_tokens: int,
        stream: bool = False,
    ) -> dict:
        complexity = self.estimate_complexity(message, history)
        use_cloud = complexity >= self.router_threshold

        logger.info("LLM routing decision", complexity=complexity, use_cloud=use_cloud, threshold=self.router_threshold)

        if use_cloud:
            result = await self.openai_client.chat(message, history, tools, system_prompt, temperature, max_tokens, stream)
            if result.get("content") and "Error" not in result.get("content", ""):
                return result

            logger.warning("Cloud LLM failed, falling back to local")
            return await self.ollama_client.chat(message, history, tools, system_prompt, temperature, max_tokens, stream)
        else:
            result = await self.ollama_client.chat(message, history, tools, system_prompt, temperature, max_tokens, stream)
            if result.get("content") and "Error" not in result.get("content", ""):
                return result

            logger.warning("Local LLM failed, falling back to cloud")
            return await self.openai_client.chat(message, history, tools, system_prompt, temperature, max_tokens, stream)