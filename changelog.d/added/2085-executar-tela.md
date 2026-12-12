- **A tela do Setup já pode executar a instalação preparada (#2085).** O comando
  `setup_instalacao_executar` entrega a ação autenticada ao executor do sistema: cópia deriva o
  destino pela base do produto quando a tela não informa um, e `Rodar` com elevação volta como
  `ElevacaoNecessaria` em vez de rodar o pacote — quem eleva é o passo aprovado. O contrato IPC
  passa a aceitar a mesma forma que a tela serializa (`tipo` + `snake_case`), agora coberto por
  teste no núcleo.
