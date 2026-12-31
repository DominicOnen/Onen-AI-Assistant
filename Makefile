.PHONY: help dev build test clean docker-up docker-down docker-logs

help:
	@echo "Onen - AI Coding Assistant"
	@echo ""
	@echo "Targets:"
	@echo "  dev           - Run development mode (Rust + Python)"
	@echo "  build         - Build release binaries"
	@echo "  test          - Run tests"
	@echo "  clean         - Clean build artifacts"
	@echo "  docker-up     - Start Docker services (Ollama, ChromaDB)"
	@echo "  docker-down   - Stop Docker services"
	@echo "  docker-logs   - View Docker logs"
	@echo "  setup         - Initial setup (install deps, pull models)"

dev: docker-up
	@echo "Starting development servers..."
	@cd rust-core && cargo tauri dev &
	@cd python-services && pip install -e . && python server.py

build:
	@echo "Building release..."
	@cd rust-core && cargo tauri build
	@cd python-services && docker build -t onen-python .

test:
	@cd rust-core && cargo test
	@cd python-services && pytest

clean:
	@cd rust-core && cargo clean
	@cd python-services && rm -rf __pycache__ .pytest_cache .mypy_cache

docker-up:
	@docker-compose up -d
	@echo "Waiting for services to be healthy..."
	@sleep 10

docker-down:
	@docker-compose down

docker-logs:
	@docker-compose logs -f

setup: docker-up
	@echo "Pulling Ollama models..."
	@docker-compose exec ollama ollama pull deepseek-coder:6b
	@docker-compose exec ollama ollama pull codellama:7b-instruct
	@echo "Generating gRPC code..."
	@cd python-services && python -m grpc_tools.protoc --proto_path=./proto --python_out=. --grpc_python_out=. ./proto/onen.proto
	@cd rust-core && cargo build
	@echo "Setup complete! Run 'make dev' to start development."

generate-proto:
	@cd python-services && python -m grpc_tools.protoc --proto_path=./proto --python_out=. --grpc_python_out=. ./proto/onen.proto
	@cd rust-core && cargo build

install-hooks:
	@echo "Installing git hooks..."
	@mkdir -p .git/hooks
	@echo "#!/bin/sh\ncargo fmt --check\ncargo clippy\ncargo test" > .git/hooks/pre-commit
	@chmod +x .git/hooks/pre-commit