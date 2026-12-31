import asyncio
import json
import structlog
from openai import AsyncOpenAI
from typing import Optional

from services.config import settings

logger = structlog.get_logger()


class OpenAIClient:
    def __init__(self, settings):
        self.settings = settings
        self.client = None
        if settings.openai_api_key:
            self.client = AsyncOpenAI(
                api_key=settings.openai_api_key,
                base_url=settings.openai_base_url,
            )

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
            return {"content": "OpenAI client not configured. Please set OPENAI_API_KEY.", "done": True}

        messages = [{"role": "system", "content": system_prompt}]
        messages.extend(history)
        messages.append({"role": "user", "content": message})

        openai_tools = []
        for tool in tools:
            openai_tools.append({
                "type": "function",
                "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": json.loads(tool.parameters),
                },
            })

        try:
            response = await self.client.chat.completions.create(
                model=self.settings.openai_model,
                messages=messages,
                tools=openai_tools if openai_tools else None,
                tool_choice="auto" if openai_tools else None,
                temperature=temperature,
                max_tokens=max_tokens,
                stream=stream,
            )

            if stream:
                return {"content": "", "tool_calls": [], "done": False, "stream": response}

            message_obj = response.choices[0].message
            tool_calls = []

            if message_obj.tool_calls:
                for tc in message_obj.tool_calls:
                    tool_calls.append({
                        "id": tc.id,
                        "name": tc.function.name,
                        "arguments": tc.function.arguments,
                    })

            return {
                "content": message_obj.content or "",
                "tool_calls": tool_calls,
                "done": True,
                "latency_ms": 0,
                "usage": {
                    "prompt_tokens": response.usage.prompt_tokens if response.usage else 0,
                    "completion_tokens": response.usage.completion_tokens if response.usage else 0,
                    "total_tokens": response.usage.total_tokens if response.usage else 0,
                },
            }

        except Exception as e:
            logger.error("OpenAI chat failed", error=str(e))
            return {"content": f"Error: {str(e)}", "tool_calls": [], "done": True}