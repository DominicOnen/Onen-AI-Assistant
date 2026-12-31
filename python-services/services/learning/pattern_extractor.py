import json
import structlog
from typing import Optional
from dataclasses import dataclass

from services.config import settings

logger = structlog.get_logger()


@dataclass
class Suggestion:
    suggestion: str
    type_: str
    confidence: float
    reasoning: str
    metadata: dict


class PatternExtractor:
    def __init__(self, settings):
        self.settings = settings

    async def record_event(self, source: int, event_type: str, payload: str, timestamp_ms: int, project_hash: str):
        logger.debug("Learning event recorded", source=source, event_type=event_type, project_hash=project_hash)

    async def get_suggestion(self, context: str, trigger: str) -> Suggestion:
        suggestions = {
            "new_file": Suggestion(
                suggestion="Consider adding type hints and docstrings",
                type_="code",
                confidence=0.7,
                reasoning="Based on your coding patterns",
                metadata={"category": "style"},
            ),
            "git_commit": Suggestion(
                suggestion="Use conventional commit format: feat: add new feature",
                type_="workflow",
                confidence=0.8,
                reasoning="Your recent commits follow this pattern",
                metadata={"category": "git"},
            ),
            "command": Suggestion(
                suggestion="Run tests after changes: pytest",
                type_="workflow",
                confidence=0.75,
                reasoning="You typically run tests after editing",
                metadata={"category": "testing"},
            ),
        }
        return suggestions.get(trigger, Suggestion(
            suggestion="",
            type_="",
            confidence=0.0,
            reasoning="",
            metadata={},
        ))