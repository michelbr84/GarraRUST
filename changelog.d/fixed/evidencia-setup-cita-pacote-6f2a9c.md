- **O portão do Setup recusa evidência de plataforma que não cita o pacote testado.** Um relatório de
  instalação limpa/atualização com `status: success` e o commit certo, mas sem nenhum `sha256` de pacote,
  provava só que algo rodou — não *qual* arquivo foi instalado — e passava como aceite. Agora o portão
  reprova com `EVIDENCIA_SEM_ARTEFATO`, nomeando o tipo e a plataforma.
