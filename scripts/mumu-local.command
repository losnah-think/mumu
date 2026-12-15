#!/bin/bash
# Run an isolated, local-only Ollama instance for the MUMU editor.
set -eu
export PATH="/opt/homebrew/bin:/usr/local/bin:$PATH"
export OLLAMA_HOST=127.0.0.1:11435
export OLLAMA_ORIGINS=https://losnah-think.github.io
export OLLAMA_NO_CLOUD=1
export OLLAMA_MODELS="$HOME/.ollama/mumu-models"
model='qwen2.5:3b'
if ! command -v ollama >/dev/null; then
  echo 'Install Ollama first. https://ollama.com/download'
  exit 1
fi
if curl -fsS --max-time 2 "http://$OLLAMA_HOST/api/version" >/dev/null 2>&1; then
  echo "이미 $OLLAMA_HOST 에서 API가 실행 중입니다."
  echo "MUMU를 실행했다면 https://losnah-think.github.io/mumu/?example=rules 에서 모델 조회를 눌러 주세요."
  exit 1
fi
mkdir -p "$OLLAMA_MODELS"
ollama serve &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true' EXIT
trap 'exit 0' INT TERM HUP
ready=false
for i in {1..40}; do
  kill -0 "$pid" 2>/dev/null || exit 1
  if curl -fsS --max-time 2 "http://$OLLAMA_HOST/api/version" >/dev/null 2>&1; then
    ready=true
    break
  fi
  sleep 0.25
done
if [ "$ready" != true ]; then
  echo "Ollama did not start on $OLLAMA_HOST." >&2
  exit 1
fi
kill -0 "$pid" 2>/dev/null || exit 1
if ! ollama show "$model" >/dev/null 2>&1; then
  echo "Downloading $model for the first run..."
  ollama pull "$model"
fi
echo "MUMU ready · http://$OLLAMA_HOST/v1 · $model"
echo "https://losnah-think.github.io/mumu/?example=rules"
echo "AI로 그리기 → 로컬 → MUMU → 모델 조회 → 주문 예제 → 초안 생성"
echo "Keep this window open. Press Ctrl+C to stop."
wait "$pid"
