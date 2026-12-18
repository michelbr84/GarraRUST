- O cofre do alvo agora escolhe explicitamente entre o chaveiro do SO e a
  alternativa criptografada própria (#2087): quando não há backend de chaveiro,
  o produto entrega o cofre em arquivo cifrado bloqueado, com desbloqueio por
  senha do usuário, em vez de ficar sem cofre. A vista recebe a origem
  (`servico`/`alternativa_propria`) e nunca há caminho para texto aberto ou
  `.env`; senha errada ou arquivo ilegível recusam sem sobrescrever o cofre.
