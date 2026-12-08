- **Criar atalho e inicializacao automatica respeita o alvo, nao o host (#2085).**
  A decisao de atalho/autostart do Garra Setup era pura e testada nas tres
  plataformas, mas validava "caminho absoluto" com `Path::is_absolute()` do
  host: todo o fixture POSIX era reprovado no CI do Windows e um caminho de
  unidade `C:\...` passava como atalho Linux. Agora a regra de caminho absoluto
  e a do sistema alvo (unidade/UNC no Windows, barra inicial no Linux/macOS).
