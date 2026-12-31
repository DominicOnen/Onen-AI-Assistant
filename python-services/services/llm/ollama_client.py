import asyncio
import json
import structlog
import ollama
from typing import Optional

from services.config import settings

logger = structlog.get_logger()


class OllamaClient:
    def __init__(self, settings):
        self.settings = settings
        self.client = None
        if settings.ollama_host:
            self.client = ollama.AsyncClient(host=settings.ollama_host)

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
        if not self.client:
            return {"content": "Ollama client not configured. Please check OLLAMA_HOST.", "done": True}

        messages = [{"role": "system", "content": system_prompt}]
        messages.extend(history)
        messages.append({"role": "user", "content": message})

        ollama_tools = []
        for tool in tools:
            ollama_tools.append({
                "type": "function",
                "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": json.loads(tool.parameters),
                },
            })

        try:
            response = await self.client.chat(
                model=self.settings.ollama_model,
                messages=messages,
                tools=ollama_tools if ollama_tools else None,
                options={
                    "temperature": temperature,
                    "num_predict": max_tokens,
                },
                stream=stream,
            )

            if stream:
                return {"content": "", "tool_calls": [], "done": False, "stream": response}

            message_obj = response.get("message", {})
            tool_calls = []

            if "tool_calls" in message_obj:
                for tc in message_obj["tool_calls"]:
                    tool_calls.append({
                        "id": tc.get("id", ""),
                        "name": tc.get("function", {}).get("name", ""),
                        "arguments": json.dumps(tc.get("function", {}).get("arguments", {})),
                    })

            return {
                "content": message_obj.get("content", ""),
                "tool_calls": tool_calls,
                "done": True,
                "latency_ms": 0,
            }

        except Exception as e:
            logger.error("Ollama chat failed", error=str(e))
            return {"content": f"Error: {str(e)}", "tool_calls": [], "done": True}