- **Tela de diretórios do Setup consome a vista por origem (#2085 S02).** A seção nova chama
  `setup_diretorios_vista` (casca: `sonda::dicas_do_sistema` + `classificar`; sonda que falha vira
  `Origem::Desconhecida`) e desenha os três papéis: campo só onde a fixação é livre, caminho e
  mensagem do gerenciador onde ele manda, nada prometido em origem desconhecida. Salvar relê as
  escolhas no core, grava o documento inteiro e revalida; `corrigir_diretorios` mostra o motivo
  estável (`iguais`, `sobreposto`, `relativo`, `nao_normalizado`, `vazio`) sem virar sucesso.
  Coberto por 6 testes Playwright novos em `crates/garraia-desktop/tests/setup.spec.ts`.
