- **O preparo de pacotes no Debian/Ubuntu conta só o que está realmente instalado (#2094, S11).**
  `dpkg-query -W` também lista entradas `config-files` (pacote removido com resto de configuração),
  e elas faziam a tela declarar o preparo completo num sistema onde a dependência faltava. A listagem
  agora carrega o status e só entra o `installed`; no host de manutenção, 36 entradas nesse estado
  deixaram de contar.
