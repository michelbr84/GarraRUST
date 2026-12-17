- **Execução do passo de instalação sem elevação implícita (#2085).** O executor recebe
  `programa` + `argumentos` separados e roda sem shell, então caminho com espaço ou acento
  continua um argumento só. Ação que exige privilégio devolve `ElevacaoNecessaria` **antes**
  de qualquer processo — quem eleva é o passo aprovado, nunca o executor comum. Cópia exige
  destino absoluto com nome de arquivo, e `destino_padrao` preserva o nome do artefato
  oficial sob o diretório do produto.
