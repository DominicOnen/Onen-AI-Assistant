use anyhow::Result;
use std::time::Duration;
use tonic::transport::{Channel, Endpoint};
use tracing::info;
use prost_types::Empty;

use super::onen_proto::*;

pub struct OnenGrpcClient {
    stt_client: onen_proto::stt_service_client::SttServiceClient<Channel>,
    tts_client: onen_proto::tts_service_client::TtsServiceClient<Channel>,
    llm_client: onen_proto::llm_service_client::LlmServiceClient<Channel>,
    skill_client: onen_proto::skill_service_client::SkillServiceClient<Channel>,
    learning_client: onen_proto::learning_service_client::LearningServiceClient<Channel>,
    system_client: onen_proto::system_service_client::SystemServiceClient<Channel>,
    health_client: onen_proto::health_service_client::HealthServiceClient<Channel>,
}

impl OnenGrpcClient {
    pub fn new() -> Result<Self> {
        let endpoint = Self::create_endpoint()?;
        let channel = endpoint.connect_lazy();

        info!("gRPC client created (lazy connection)");

        Ok(Self {
            stt_client: onen_proto::stt_service_client::SttServiceClient::new(channel.clone()),
            tts_client: onen_proto::tts_service_client::TtsServiceClient::new(channel.clone()),
            llm_client: onen_proto::llm_service_client::LlmServiceClient::new(channel.clone()),
            skill_client: onen_proto::skill_service_client::SkillServiceClient::new(channel.clone()),
            learning_client: onen_proto::learning_service_client::LearningServiceClient::new(channel.clone()),
            system_client: onen_proto::system_service_client::SystemServiceClient::new(channel.clone()),
            health_client: onen_proto::health_service_client::HealthServiceClient::new(channel.clone()),
        })
    }

    fn create_endpoint() -> Result<Endpoint> {
        let addr = "http://127.0.0.1:50051".parse()?;
        let endpoint = Endpoint::from_shared(addr.to_string())?
            .timeout(std::time::Duration::from_secs(10))
            .connect_timeout(std::time::Duration::from_secs(5))
            .tcp_keepalive(Some(std::time::Duration::from_secs(30)))
            .http2_keep_alive_interval(std::time::Duration::from_secs(30))
            .keep_alive_timeout(std::time::Duration::from_secs(10));

        Ok(endpoint)
    }

    pub async fn health_check(&mut self) -> Result<bool> {
        let request = tonic::Request::new(Empty {});
        let response = self.health_client.check(request).await?;
        Ok(response.into_inner().status() == 0)
    }

    pub async fn send_audio_chunk(&mut self, chunk: &crate::audio::AudioChunk) -> Result<()> {
        let request = tonic::Request::new(STTRequest {
            audio: Some(AudioChunk {
                data: chunk.data.iter().map(|&f| (f * 32767.0) as i16).collect::<Vec<i16>>().into(),
                sample_rate: chunk.sample_rate as i32,
                channels: chunk.channels as i32,
                timestamp_ms: chunk.timestamp_ms,
                is_final: chunk.is_final,
            }),
            language: "en".to_string(),
            stream: true,
        });

        let _ = self.stt_client.transcribe(request).await?;
        Ok(())
    }

    pub async fn transcribe_once(&mut self, audio: Vec<f32>, sample_rate: u32) -> Result<String> {
        let request = tonic::Request::new(STTRequest {
            audio: Some(AudioChunk {
                data: audio.iter().map(|&f| (f * 32767.0) as i16).collect::<Vec<i16>>().into(),
                sample_rate: sample_rate as i32,
                channels: 1,
                timestamp_ms: chrono::Utc::now().timestamp_millis(),
                is_final: true,
            }),
            language: "en".to_string(),
            stream: false,
        });

        let response = self.stt_client.transcribe_once(request).await?;
        Ok(response.into_inner().text)
    }

    pub async fn synthesize(&mut self, text: &str, voice_id: &str) -> Result<Vec<f32>> {
        let request = tonic::Request::new(TTSRequest {
            text: text.to_string(),
            voice_id: voice_id.to_string(),
            speed: 1.0,
            language: "en".to_string(),
            stream: false,
        });

        let response = self.tts_client.synthesize_once(request).await?;
        let audio_data = response.into_inner().audio;

        let samples: Vec<f32> = audio_data
            .chunks_exact(2)
            .map(|chunk| i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32767.0)
            .collect();

        Ok(samples)
    }

    pub async fn chat(&mut self, message: &str, history: Vec<ChatMessage>) -> Result<String> {
        let tools = self.get_available_tools().await?;

        let request = tonic::Request::new(LLMRequest {
            user_message: message.to_string(),
            history: history.into_iter().map(|m| ChatMessage {
                role: m.role,
                content: m.content,
                tool_call_id: m.tool_call_id,
            }).collect(),
            available_tools: tools,
            system_prompt: Self::system_prompt(),
            temperature: 0.3,
            max_tokens: 2000,
            stream: false,
        });

        let response = self.llm_client.chat_once(request).await?;
        let inner = response.into_inner();

        if !inner.tool_calls.is_empty() {
            return self.handle_tool_calls(inner.tool_calls).await;
        }

        Ok(inner.content)
    }

    async fn get_available_tools(&mut self) -> Result<Vec<ToolSchema>> {
        let request = tonic::Request::new(Empty {});
        let mut stream = self.skill_client.list_skills(request).await?.into_inner();
        let mut tools = Vec::new();

        while let Some(skill) = stream.message().await? {
            tools.extend(skill.tools);
        }

        Ok(tools)
    }

    async fn handle_tool_calls(&mut self, tool_calls: Vec<ToolCall>) -> Result<String> {
        let mut results = Vec::new();

        for call in tool_calls {
            let request = tonic::Request::new(SkillRequest {
                skill: "coding".to_string(),
                tool: call.name.clone(),
                arguments: call.arguments.clone(),
                context: std::collections::HashMap::new(),
            });

            let response = self.skill_client.execute(request).await?;
            let result = response.into_inner().result;

            results.push(ToolResult {
                id: call.id,
                result,
                error: false,
            });
        }

        let follow_up = tonic::Request::new(LLMRequest {
            user_message: "".to_string(),
            history: vec![],
            available_tools: vec![],
            system_prompt: Self::system_prompt(),
            temperature: 0.0,
            max_tokens: 500,
            stream: false,
        });

        let response = self.llm_client.chat_once(follow_up).await?;
        Ok(response.into_inner().content)
    }

    fn system_prompt() -> String {
        r#"You are Onen, an AI coding assistant and system automation tool.
You help with:
- Writing, reading, and refactoring code
- Git operations
- Running tests and commands
- System control (volume, brightness, apps)
- Home Assistant integration
- Learning user patterns and preferences

Be concise, practical, and proactive. Use tools when appropriate."#.to_string()
    }

    pub async fn execute_skill(&mut self, skill: &str, tool: &str, args: &str) -> Result<String> {
        let request = tonic::Request::new(SkillRequest {
            skill: skill.to_string(),
            tool: tool.to_string(),
            arguments: args.to_string(),
            context: std::collections::HashMap::new(),
        });

        let response = self.skill_client.execute(request).await?;
        Ok(response.into_inner().result)
    }

    pub async fn record_learning_event(
        &mut self,
        source: &str,
        event_type: &str,
        payload: &str,
        project_hash: &str,
    ) -> Result<()> {
        let request = tonic::Request::new(LearningEvent {
            source: match source {
                "lsp" => 0,
                "shell" => 1,
                "git" => 2,
                "filesystem" => 3,
                _ => 0,
            },
            event_type: event_type.to_string(),
            payload: payload.to_string(),
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            project_hash: project_hash.to_string(),
        });

        let _ = self.learning_client.record_event(request).await?;
        Ok(())
    }

    pub async fn get_suggestion(&mut self, context: &str, trigger: &str) -> Result<String> {
        let request = tonic::Request::new(SuggestionRequest {
            context: context.to_string(),
            trigger: trigger.to_string(),
        });

        let response = self.learning_client.get_suggestion(request).await?;
        Ok(response.into_inner().suggestion)
    }

    pub async fn execute_system(&mut self, action: i32, payload: &str) -> Result<String> {
        let request = tonic::Request::new(SystemRequest {
            action,
            payload: payload.to_string(),
        });

        let response = self.system_client.execute(request).await?;
        Ok(response.into_inner().result)
    }
}