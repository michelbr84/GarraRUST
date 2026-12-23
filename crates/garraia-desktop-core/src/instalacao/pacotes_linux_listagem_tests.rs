//! Teste RED da fatia: a casca precisa do par (programa, argumentos) da
//! listagem — inventar o comando na casca desacoplaria o comando do parser que
//! o consome.
use super::pacotes_linux::{
    Alvo, Gerenciador, Preparo, comando_de_listagem, gerenciador_do_os_release, preparo,
    presentes_da_listagem,
};

#[test]
fn comando_de_listagem_acompanha_o_parser_da_listagem() {
    let apt = comando_de_listagem(Gerenciador::Apt).expect("apt tem listagem");
    assert_eq!(apt.programa, "dpkg-query");
    assert!(apt.argumentos.contains(&"-W"));
    let fmt_apt = apt
        .argumentos
        .iter()
        .find(|a| a.starts_with("-f="))
        .expect("formato do dpkg-query");
    assert_eq!(*fmt_apt, "-f=${Package}\\t${db:Status-Status}\\n");

    let dnf = comando_de_listagem(Gerenciador::Dnf).expect("dnf tem listagem");
    assert_eq!(dnf.programa, "rpm");
    assert!(dnf.argumentos.contains(&"-qa"));
}

#[test]
fn gerenciador_desconhecido_nao_tem_comando_de_listagem() {
    assert!(comando_de_listagem(Gerenciador::Desconhecido).is_none());
}

#[test]
fn formato_declarado_produz_um_nome_por_linha() {
    // O formato termina na escape de nova linha: sem isso a saída viria numa
    // linha só e `presentes_da_listagem` leria um pacote inexistente.
    for g in [Gerenciador::Apt, Gerenciador::Dnf] {
        let c = comando_de_listagem(g).expect("comando");
        let fmt = c
            .argumentos
            .iter()
            .find(|a| a.contains('%') || a.starts_with("-f="))
            .expect("argumento de formato");
        assert!(
            fmt.ends_with("\\n"),
            "formato de {g:?} sem escape de nova linha: {fmt}"
        );
    }

    // Round-trip: a saída que o formato acima produz é o que o parser espera.
    let saida = "webkit2gtk4.1\ngtk3\n";
    let presentes = presentes_da_listagem(saida);
    assert_eq!(presentes, vec!["webkit2gtk4.1", "gtk3"]);
    let refs: Vec<&str> = presentes.iter().map(String::as_str).collect();
    assert!(matches!(
        preparo(Alvo::Rpm, &refs, Gerenciador::Dnf),
        Preparo::Completo { .. }
    ));
}

/// Sonda real: executa **neste host** o comando declarado e alimenta o preparo.
///
/// `#[ignore]` de propósito — só roda onde o gerenciador existe (CI Linux e a
/// máquina de manutenção). Coleta vazia é falha explícita, nunca "verde por não
/// ter olhado nada".
#[test]
#[ignore = "executa o gerenciador do host; rode com --ignored"]
fn listagem_real_do_host_alimenta_o_preparo() {
    use std::process::Command;

    let os_release = std::fs::read_to_string("/etc/os-release").expect("os-release legivel");
    let g = gerenciador_do_os_release(&os_release);
    let cmd = comando_de_listagem(g).expect("host com gerenciador declarado");
    let saida = Command::new(cmd.programa)
        .args(cmd.argumentos)
        .output()
        .expect("executa a listagem");
    assert!(saida.status.success(), "listagem rc != 0: {g:?}");
    let texto = String::from_utf8_lossy(&saida.stdout);
    let presentes = presentes_da_listagem(&texto);
    assert!(
        !presentes.is_empty(),
        "coleta vazia de {g:?}: o parser nao pode ser aprovado sem elementos examinados"
    );
    assert!(
        presentes.iter().all(|p| !p.contains(' ')),
        "nome com espaco"
    );
    // Ponto real do defeito: entrada `config-files` do dpkg não pode aparecer
    // como instalada. Mede no host, não na fixture.
    if let Some((nome, status)) = texto
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .find(|(_, s)| s.trim() != "installed")
    {
        assert!(
            !presentes.iter().any(|p| p == nome.trim()),
            "{} ({}) apareceu como instalado",
            nome.trim(),
            status.trim()
        );
    }
    let refs: Vec<&str> = presentes.iter().map(String::as_str).collect();
    let p = preparo(Alvo::Deb, &refs, g);
    match p {
        Preparo::Completo { .. } | Preparo::Bloqueado { .. } => {}
    }
    eprintln!(
        "host {g:?}: {} pacotes lidos, preparo consistente",
        presentes.len()
    );
}
