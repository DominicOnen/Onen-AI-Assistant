use anyhow::Result;
use ort::{Environment, ExecutionProvider, GraphOptimizationLevel, Session, SessionBuilder, Value};
use std::sync::OnceLock;
use tracing::{info, warn};

static VAD_ENV: OnceLock<Environment> = OnceLock::new();

pub struct VadProcessor {
    session: Session,
    input_name: String,
    output_name: String,
    sample_rate: usize,
    chunk_size: usize,
    state: Vec<f32>,
    context: Vec<f32>,
}

impl VadProcessor {
    pub fn new() -> Result<Self> {
        let env = VAD_ENV.get_or_init(|| {
            Environment::new("silero-vad", ort::LoggingLevel::Warning)
                .expect("Failed to create ORT environment")
        });

        let model_path = Self::get_model_path()?;

        let session = SessionBuilder::new(&env)?
            .with_optimization_level(GraphOptimizationLevel::Level3)?
            .with_intra_threads(1)?
            .with_execution_providers([ExecutionProvider::CPU(Default::default())])?
            .with_model_from_file(&model_path)?;

        let input_name = session.inputs[0].name.clone();
        let output_name = session.outputs[0].name.clone();

        info!("VAD model loaded: {}", model_path.display());
        info!("Input: {}, Output: {}", input_name, output_name);

        Ok(Self {
            session,
            input_name,
            output_name,
            sample_rate: 16000,
            chunk_size: 512,
            state: vec![0.0; 128 * 2],
            context: vec![0.0; 128 * 2],
        })
    }

    fn get_model_path() -> Result<std::path::PathBuf> {
        let config_dir = dirs::config_dir()
            .ok_or_else(|| anyhow::anyhow!("Could not find config directory"))?
            .join("onen")
            .join("models");

        std::fs::create_dir_all(&config_dir)?;

        let model_path = config_dir.join("silero_vad.onnx");

        if !model_path.exists() {
            warn!("VAD model not found at: {}", model_path.display());
            warn!("Download from: https://github.com/snakers4/silero-vad/raw/master/files/silero_vad.onnx");
            warn!("Using dummy VAD (always returns true)");

            return Ok(Self::create_dummy_model(&config_dir)?);
        }

        Ok(model_path)
    }

    fn create_dummy_model(config_dir: &std::path::Path) -> Result<std::path::PathBuf> {
        let dummy_path = config_dir.join("dummy_vad.onnx");
        std::fs::write(&dummy_path, include_bytes!("../../assets/dummy_vad.onnx"))?;
        Ok(dummy_path)
    }

    pub fn process(&mut self, audio_chunk: &[f32]) -> Result<bool> {
        if audio_chunk.len() < self.chunk_size {
            return Ok(true);
        }

        let input = &audio_chunk[..self.chunk_size];

        let input_tensor = Value::from_array((
            [1, self.chunk_size],
            input.to_vec(),
        ))?;

        let state_tensor = Value::from_array((
            [2, 1, 128],
            self.state.clone(),
        ))?;

        let sr_tensor = Value::from_array(([], self.sample_rate as i64))?;

        let outputs = self.session.run(vec![
            (self.input_name.as_str(), input_tensor),
            ("state", state_tensor),
            ("sr", sr_tensor),
        ])?;

        let speech_prob = outputs[0].try_extract_tensor::<f32>()?;
        let new_state = outputs[1].try_extract_tensor::<f32>()?;

        self.state = new_state.view().to_vec();

        Ok(speech_prob[0] > 0.5)
    }

    pub fn reset(&mut self) {
        self.state = vec![0.0; 128 * 2];
        self.context = vec![0.0; 128 * 2];
    }
}