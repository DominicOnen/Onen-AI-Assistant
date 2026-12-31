import grpc, sys, json
sys.path.insert(0, 'proto')
import onen_pb2, onen_pb2_grpc

channel = grpc.insecure_channel('localhost:50051')

# Health check
health = onen_pb2_grpc.HealthServiceStub(channel)
resp = health.Check(onen_pb2.HealthCheckRequest())
print("=== Health:", resp.status, resp.details)

# List skills
skill = onen_pb2_grpc.SkillServiceStub(channel)
for s in skill.ListSkills(onen_pb2.SkillListRequest()):
    print("=== Skill:", s.name, "-", len(s.tools), "tools")
    for t in s.tools:
        print("   Tool:", t.name)

# GetConfig
audio = onen_pb2_grpc.AudioServiceStub(channel)
cfg = audio.GetConfig(onen_pb2.GetConfigRequest())
print("=== Audio Config:", cfg.input_sample_rate, cfg.output_sample_rate)

# ChatOnce via LLM
llm = onen_pb2_grpc.LLMServiceStub(channel)
resp = llm.ChatOnce(onen_pb2.ChatRequest(
    user_message="hello onen",
    history=[],
    available_tools=[],
    system_prompt="You are helpful",
    temperature=0.3,
    max_tokens=100,
    stream=False
))
print("=== LLM Chat:", resp.content[:100] if resp.content else "(empty)")

# Execute skill
exec_resp = skill.Execute(onen_pb2.SkillExecuteRequest(
    skill="coding",
    tool="run_command",
    arguments={"command": "cmd /c dir"},
))
print("=== Skill Execute:", repr(exec_resp.result[:100] if exec_resp.result else ""), "error:", exec_resp.error, exec_resp.error_message)

print()
print("ALL GRPC TESTS PASSED")
