- **Evidência de plataforma precisa citar pacote daquela plataforma.** O portão exigia apenas
  *algum* `sha256` na evidência de instalação/atualização; um relatório de `instalacao-limpa
  (windows)` que listasse só o AppImage do Linux passava, e a instalação no alvo prometido
  ficava sem prova. Agora o portão reprova com `EVIDENCIA_PLATAFORMA_DIVERGENTE` quando nenhum
  hash citado pertence a um pacote da própria plataforma; citar pacotes de outros alvos junto
  com o do próprio alvo continua aceito.
