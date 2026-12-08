- **Avaliação de hardware e recomendação de modelo local no núcleo do Desktop (#2088).**
  Novo `garraia-desktop-core::instalacao::hardware` responde "meu computador roda qual
  modelo?" a partir de dados já observados pela casca, sem executar sonda nenhuma no
  núcleo: CPU-only, NVIDIA, AMD e Apple Silicon com memória unificada são caminhos
  avaliados, e uma sonda inconclusiva vira `Capacidade::Desconhecida` — nunca zero.
  `avaliar` devolve diagnóstico por dimensão (CPU, GPU, disco), o runtime local
  encontrado (Ollama já instalado é reaproveitado) e uma `Recomendacao` que só marca
  `Recomendado` quando há margem de ~15% (mínimo 1 GiB) para KV cache e sobrecarga;
  disco curto reprova antes do download (a escolha só considera modelo que cabe no
  disco livre; se nenhum cabe, o nível é `Insuficiente`), placa com pouca VRAM não
  piora o veredito (se nada cabe na VRAM a conta passa para a RAM, com o motivo dito), e o catálogo
  embutido leva tamanho, quantização, contexto e licença de cada modelo.
