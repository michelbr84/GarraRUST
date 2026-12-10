- **Garra Setup (#2088, S05):** a sondagem do host ganhou implementação real no núcleo
  (`instalacao::sonda_host`): lê `/proc/meminfo`, varre `/sys/class/drm` por placa com
  vendor conhecido, pega VRAM da AMD em `mem_info_vram_total`, a da NVIDIA em
  `/proc/driver/nvidia/gpus/<bus>/information` (`vram_de_informacao_nvidia`, unidade
  conferida) e mede o disco livre por `statvfs` no destino do produto — ou no ancestral
  existente mais próximo, antes de o diretório existir. Apple Silicon aparece como
  memória unificada; macOS Intel e Windows saem `desconhecido` em vez de "sem GPU".
  A casca ganhou o comando `setup_verificar_computador`, que roda a leitura fora do
  thread da interface e devolve `Diagnostico` com recomendação e motivo; se a sonda
  estourar o prazo, a tela recebe tudo `desconhecido` em vez de travar. Doze testes
  novos com host falso (nenhum lê `/proc` da máquina) e dois de I/O real em árvore
  temporária.
- **Garra Setup (#2088, S05):** no macOS a RAM total passa a vir de `sysctl -n hw.memsize`
  (`ram_de_sysctl`, valor 0 ou fora de `u64` = desconhecido, nunca zero), em vez de sair
  sempre `desconhecido` por falta de `/proc/meminfo`. É o que alimenta a memória unificada
  do Apple Silicon na recomendação de modelo local.
