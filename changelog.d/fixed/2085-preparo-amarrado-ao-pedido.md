- **O preparo da instalação fica amarrado ao pedido oficial resolvido (#2085).** A tela não
  escolhe mais asset nem URL de assinatura: `setup_instalacao_preparar` confere o asset e o
  `.sig` contra o `PedidoOficial` que `setup_download_resolver` guardou no Rust — pedir o asset
  de uma tag antiga com a assinatura dela passa a ser recusado. A consulta ao `.sig` não segue
  redirect e tem teto de 8 KiB; corpo maior não é assinatura.
