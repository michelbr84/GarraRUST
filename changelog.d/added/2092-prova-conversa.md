- **Prova de conversa ponta a ponta do Setup (#2092, S09).**
  `garraia-desktop-core::instalacao::verificacao` define quando a etapa final do Setup
  pode ser marcada como validada: pré-voo por componente (binário, destino, configuração,
  cofre, processo, provedor e canal) com motivo e ação; prova com identificador único,
  correlação e as fases recebimento → processamento → resposta no mesmo canal, chat,
  modelo, conta e runtime; recusa de resposta duplicada ou fora do prazo; entrega por
  recibo técnico ou confirmação guiada do usuário, registrando o limite quando não há
  recibo de visualização. A evidência é amarrada à versão, instalação, revisão da
  configuração, modelo, conta, canal, chat e digest do prompt, e qualquer mudança a
  invalida. `Aceite::avaliar` devolve `TesteConcluido`, que só existe após prova
  completa e entrega aceita; o relatório exportável emite apenas códigos de estado,
  sem token, chat, conta ou conteúdo da mensagem.
  A prova tambem recusa evento com instante anterior ao do evento ja aceito (`ForaDeOrdem`):
  a ordem das fases sozinha deixava passar processamento datado antes do recebimento.
