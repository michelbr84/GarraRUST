- **O instalador Windows volta a montar o runtime Node em imagens sem `unzip`.** A imagem nova dos
  runners Windows do GitHub Actions nao traz `unzip` no Git Bash e o build do MSI parava em
  "unzip nao encontrado"; a extracao do `.zip` (ja verificado por GPG e SHA-256) cai no `zipfile` do
  Python quando o `unzip` falta.
