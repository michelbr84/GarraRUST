- **Sessão Cloud conectada atravessa o cofre sozinha (#2090).** `Sessao::gravar_no_cofre` grava a sessão
  **provada** (somente estado `Conectada`) com o contrato, a conta, a instância, os modelos e o prazo
  atuais da conexão, sempre pela porta única `nuvem_persistencia` — pedido em andamento ou conta apenas
  autorizada são recusa nomeada e não sobrescrevem o cofre. `Sessao::desconectar_apagando` encerra a
  conexão em memória e apaga a sessão do cofre; se o cofre recusar, a memória continua desconectada e o
  erro sobe para a tela não dar o logout como persistido. Repetir o logout é idempotente.
