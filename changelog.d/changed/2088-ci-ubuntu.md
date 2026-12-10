- **CI (desktop):** o job "UI do Assistente de Primeiro Uso (Playwright)" passa a rodar em
  `ubuntu-24.04` fixo. O `ubuntu-latest` virou 26.04 em 2026-12-10 e o `playwright install
  --with-deps` morria em "Unable to locate package" (fonts-unifont, xfonts-*), sem nunca
  executar o spec. Reavaliar quando os pacotes existirem na imagem nova.
