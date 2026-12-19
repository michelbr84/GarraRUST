- **O cofre de credenciais grava por troca atomica e nasce 0600 (#2087).** `CredentialVault::save`
  escrevia direto no arquivo final: uma queda no meio do `write` truncava o cofre e a unica
  credencial valida da instalacao se perdia. Agora o conteudo vai para um temporario no mesmo
  diretorio, sincroniza, e so entao substitui o arquivo por `rename`; falha em qualquer passo
  remove o temporario e mantem o cofre anterior legivel. No Unix o cofre fica `0600` e o
  diretorio `credentials/` `0700` -- `ConfigLoader::ensure_dirs` tambem aperta o diretorio ja
  existente de instalacoes antigas (antes o arquivo nascia com a permissao do umask, 0644). O Windows mantem
  caminho de troca com restauracao do anterior quando o rename nao sobrescreve.
