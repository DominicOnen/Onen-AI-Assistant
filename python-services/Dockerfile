FROM python:3.11-slim

WORKDIR /app

RUN apt-get update && apt-get install -y \
    build-essential \
    cmake \
    libprotobuf-dev \
    protobuf-compiler \
    git \
    curl \
    && rm -rf /var/lib/apt/lists/*

RUN pip install --no-cache-dir --upgrade pip setuptools wheel

RUN pip install --no-cache-dir \
    faster-whisper \
    elevenlabs \
    openai \
    ollama \
    langgraph \
    langchain-core \
    langchain-openai \
    chromadb \
    sentence-transformers \
    torch \
    torchaudio \
    onnxruntime \
    soundfile \
    pydub \
    httpx \
    grpcio \
    grpcio-tools \
    protobuf \
    pydantic \
    pydantic-settings \
    python-dotenv \
    python-multipart \
    python-json-logger \
    structlog \
    watchdog \
    pyyaml

COPY pyproject.toml .
RUN pip install --no-cache-dir -e .

COPY proto/ ./proto/
RUN python -m grpc_tools.protoc \
    --proto_path=./proto \
    --python_out=. \
    --grpc_python_out=. \
    ./proto/onen.proto

COPY . .

EXPOSE 8000 50051

CMD ["python", "server.py"]