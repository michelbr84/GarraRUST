- **Plano concreto de instalação e atualização no núcleo do Desktop (#2085).** Novo
  módulo `garraia-desktop-core::instalacao::plano` transforma o resultado do pré-voo em
  um plano ordenado de etapas — baixar, verificar artefato, instalar/substituir, criar
  atalho — com custo de download e de disco por passo. A elevação é pedida só onde é
  necessária: instalar por gerenciador nativo sempre, substituir binário apenas quando
  o destino é diretório do sistema, e nunca em download, verificação ou atalho. Troca
  de formato (deb → AppImage) inclui remoção prévia marcada como destrutiva, exigindo
  confirmação explícita em vez de remoção silenciosa. O plano recusa diretórios que se
  sobrepõem — configuração dentro do programa seria apagada no upgrade; programa dentro
  dos dados entraria no backup e sumiria na restauração — e recusa origem desconhecida
  em vez de prometer sobrescrita segura. Atualização não inclui etapa que reescreva
  configuração: os dados são preservados fora da substituição do binário.
