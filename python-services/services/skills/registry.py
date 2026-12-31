import json
import structlog
from typing import Optional
from dataclasses import dataclass, field
from pathlib import Path

from services.config import settings

logger = structlog.get_logger()


@dataclass
class ToolSchema:
    name: str
    description: str
    parameters: str
    handler: callable = field(default=None, repr=False)


@dataclass
class Skill:
    name: str
    description: str
    tools: list[ToolSchema] = field(default_factory=list)


class SkillRegistry:
    def __init__(self, settings):
        self.settings = settings
        self.skills: dict[str, Skill] = {}
        self._register_core_skills()

    def _register_core_skills(self):
        self.register_skill(Skill(
            name="coding",
            description="Code operations: read, write, search, edit, test, build, debug",
            tools=[
                ToolSchema(
                    name="read_file",
                    description="Read a file from the workspace",
                    parameters=json.dumps({
                        "type": "object",
                        "properties": {"path": {"type": "string"}},
                        "required": ["path"],
                    }),
                    handler=self._read_file,
                ),
                ToolSchema(
                    name="write_file",
                    description="Write content to a file",
                    parameters=json.dumps({
                        "type": "object",
                        "properties": {"path": {"type": "string"}, "content": {"type": "string"}},
                        "required": ["path", "content"],
                    }),
                    handler=self._write_file,
                ),
                ToolSchema(
                    name="search_code",
                    description="Search for code patterns in workspace",
                    parameters=json.dumps({
                        "type": "object",
                        "properties": {"pattern": {"type": "string"}, "path": {"type": "string"}},
                        "required": ["pattern"],
                    }),
                    handler=self._search_code,
                ),
                ToolSchema(
                    name="run_tests",
                    description="Run tests for a project",
                    parameters=json.dumps({
                        "type": "object",
                        "properties": {"path": {"type": "string"}},
                        "required": ["path"],
                    }),
                    handler=self._run_tests,
                ),
                ToolSchema(
                    name="build_project",
                    description="Build a project",
                    parameters=json.dumps({
                        "type": "object",
                        "properties": {"path": {"type": "string"}},
                        "required": ["path"],
                    }),
                    handler=self._build_project,
                ),
                ToolSchema(
                    name="run_command",
                    description="Run a shell command",
                    parameters=json.dumps({
                        "type": "object",
                        "properties": {"command": {"type": "string"}, "args": {"type": "array", "items": {"type": "string"}}, "cwd": {"type": "string"}},
                        "required": ["command"],
                    }),
                    handler=self._run_command,
                ),
            ],
        ))

        self.register_skill(Skill(
            name="system",
            description="System control: volume, brightness, apps, clipboard, power",
            tools=[
                ToolSchema(
                    name="get_volume",
                    description="Get system volume",
                    parameters=json.dumps({"type": "object", "properties": {}}),
                    handler=self._get_volume,
                ),
                ToolSchema(
                    name="set_volume",
                    description="Set system volume (0.0-1.0)",
                    parameters=json.dumps({
                        "type": "object",
                        "properties": {"volume": {"type": "number", "minimum": 0, "maximum": 1}},
                        "required": ["volume"],
                    }),
                    handler=self._set_volume,
                ),
                ToolSchema(
                    name="launch_app",
                    description="Launch an application",
                    parameters=json.dumps({
                        "type": "object",
                        "properties": {"path": {"type": "string"}, "args": {"type": "array", "items": {"type": "string"}}},
                        "required": ["path"],
                    }),
                    handler=self._launch_app,
                ),
                ToolSchema(
                    name="get_clipboard",
                    description="Get clipboard content",
                    parameters=json.dumps({"type": "object", "properties": {}}),
                    handler=self._get_clipboard,
                ),
                ToolSchema(
                    name="set_clipboard",
                    description="Set clipboard content",
                    parameters=json.dumps({
                        "type": "object",
                        "properties": {"text": {"type": "string"}},
                        "required": ["text"],
                    }),
                    handler=self._set_clipboard,
                ),
            ],
        ))

        self.register_skill(Skill(
            name="smart_home",
            description="Home Assistant integration",
            tools=[
                ToolSchema(
                    name="ha_call_service",
                    description="Call a Home Assistant service",
                    parameters=json.dumps({
                        "type": "object",
                        "properties": {"domain": {"type": "string"}, "service": {"type": "string"}, "entity_id": {"type": "string"}, "data": {"type": "object"}},
                        "required": ["domain", "service"],
                    }),
                    handler=self._ha_call_service,
                ),
                ToolSchema(
                    name="ha_get_state",
                    description="Get entity state from Home Assistant",
                    parameters=json.dumps({
                        "type": "object",
                        "properties": {"entity_id": {"type": "string"}},
                        "required": ["entity_id"],
                    }),
                    handler=self._ha_get_state,
                ),
            ],
        ))

    def register_skill(self, skill: Skill):
        self.skills[skill.name] = skill
        logger.info("Registered skill", name=skill.name, tools=len(skill.tools))

    async def list_skills(self) -> list[Skill]:
        return list(self.skills.values())

    async def execute(self, skill_name: str, tool_name: str, arguments: str, context: dict) -> dict:
        skill = self.skills.get(skill_name)
        if not skill:
            return {"error": True, "error_message": f"Skill not found: {skill_name}"}

        tool = next((t for t in skill.tools if t.name == tool_name), None)
        if not tool:
            return {"error": True, "error_message": f"Tool not found: {tool_name}"}

        if not tool.handler:
            return {"error": True, "error_message": f"No handler for tool: {tool_name}"}

        try:
            args = json.loads(arguments) if arguments else {}
            result = await tool.handler(args, context)
            return {"result": json.dumps(result), "error": False, "latency_ms": 0}
        except Exception as e:
            logger.error("Skill execution failed", skill=skill_name, tool=tool_name, error=str(e))
            return {"error": True, "error_message": str(e), "latency_ms": 0}

    async def _read_file(self, args: dict, context: dict) -> dict:
        path = Path(args["path"])
        if not path.exists():
            return {"error": "File not found"}
        return {"content": path.read_text()}

    async def _write_file(self, args: dict, context: dict) -> dict:
        path = Path(args["path"])
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(args["content"])
        return {"success": True}

    async def _search_code(self, args: dict, context: dict) -> dict:
        import subprocess
        pattern = args["pattern"]
        search_path = args.get("path", ".")
        result = subprocess.run(["rg", "--json", pattern, search_path], capture_output=True, text=True)
        matches = []
        for line in result.stdout.splitlines():
            try:
                data = json.loads(line)
                if data.get("type") == "match" and data.get("data"):
                    matches.append(data["data"])
            except:
                pass
        return {"matches": matches[:50]}

    async def _run_tests(self, args: dict, context: dict) -> dict:
        import subprocess
        path = Path(args["path"])
        result = subprocess.run(["python", "-m", "pytest", str(path), "-v", "--tb=short"], capture_output=True, text=True, cwd=path)
        return {"stdout": result.stdout, "stderr": result.stderr, "returncode": result.returncode}

    async def _build_project(self, args: dict, context: dict) -> dict:
        import subprocess
        path = Path(args["path"])
        if (path / "Cargo.toml").exists():
            result = subprocess.run(["cargo", "build"], capture_output=True, text=True, cwd=path)
        elif (path / "package.json").exists():
            result = subprocess.run(["npm", "run", "build"], capture_output=True, text=True, cwd=path)
        elif (path / "pyproject.toml").exists():
            result = subprocess.run(["pip", "install", "-e", "."], capture_output=True, text=True, cwd=path)
        else:
            return {"error": "Unknown project type"}
        return {"stdout": result.stdout, "stderr": result.stderr, "returncode": result.returncode}

    async def _run_command(self, args: dict, context: dict) -> dict:
        import subprocess
        cmd = args["command"]
        cmd_args = args.get("args", [])
        cwd = args.get("cwd", ".")
        result = subprocess.run([cmd] + cmd_args, capture_output=True, text=True, cwd=cwd)
        return {"stdout": result.stdout, "stderr": result.stderr, "returncode": result.returncode}

    async def _get_volume(self, args: dict, context: dict) -> dict:
        return {"volume": 0.5}

    async def _set_volume(self, args: dict, context: dict) -> dict:
        return {"success": True, "volume": args["volume"]}

    async def _launch_app(self, args: dict, context: dict) -> dict:
        import subprocess
        path = args["path"]
        cmd_args = args.get("args", [])
        subprocess.Popen([path] + cmd_args)
        return {"success": True}

    async def _get_clipboard(self, args: dict, context: dict) -> dict:
        return {"text": ""}

    async def _set_clipboard(self, args: dict, context: dict) -> dict:
        return {"success": True}

    async def _ha_call_service(self, args: dict, context: dict) -> dict:
        return {"success": True}

    async def _ha_get_state(self, args: dict, context: dict) -> dict:
        return {"state": "unknown"}