import structlog
from pathlib import Path

from services.config import settings

logger = structlog.get_logger()


class VectorStore:
    def __init__(self, settings):
        self.settings = settings
        self.client = None
        self.collection = None
        self._init_db()

    def _init_db(self):
        try:
            import chromadb
            from chromadb.config import Settings as ChromaSettings

            db_path = Path(settings.chroma_db_path).expanduser()
            db_path.mkdir(parents=True, exist_ok=True)

            self.client = chromadb.PersistentClient(
                path=str(db_path),
                settings=ChromaSettings(anonymized_telemetry=False),
            )

            self.collection = self.client.get_or_create_collection(
                name="onen_memory",
                metadata={"hnsw:space": "cosine"},
            )

            logger.info("Vector store initialized", path=str(db_path))

        except ImportError:
            logger.warning("ChromaDB not installed. Memory features disabled.")
        except Exception as e:
            logger.error("Failed to initialize vector store", error=str(e))

    async def add_memory(self, content: str, metadata: dict, memory_id: str):
        if not self.collection:
            return

        try:
            from sentence_transformers import SentenceTransformer
            model = SentenceTransformer(settings.embedding_model)
            embedding = model.encode(content).tolist()

            self.collection.add(
                ids=[memory_id],
                embeddings=[embedding],
                documents=[content],
                metadatas=[metadata],
            )

        except Exception as e:
            logger.error("Failed to add memory", error=str(e))

    async def search_memory(self, query: str, n_results: int = 5) -> list[dict]:
        if not self.collection:
            return []

        try:
            from sentence_transformers import SentenceTransformer
            model = SentenceTransformer(settings.embedding_model)
            query_embedding = model.encode(query).tolist()

            results = self.collection.query(
                query_embeddings=[query_embedding],
                n_results=n_results,
            )

            memories = []
            for i in range(len(results["ids"][0])):
                memories.append({
                    "id": results["ids"][0][i],
                    "content": results["documents"][0][i],
                    "metadata": results["metadatas"][0][i],
                    "distance": results["distances"][0][i],
                })

            return memories

        except Exception as e:
            logger.error("Failed to search memory", error=str(e))
            return []

    async def delete_memory(self, memory_id: str):
        if not self.collection:
            return

        try:
            self.collection.delete(ids=[memory_id])
        except Exception as e:
            logger.error("Failed to delete memory", error=str(e))