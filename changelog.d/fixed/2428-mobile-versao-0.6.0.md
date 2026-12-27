- **Garra Mobile acompanha a versao da release: `0.6.0+20` (#2428).** O
  candidato da 0.6.0 ainda trazia `0.5.4+17` no `pubspec.yaml` e no
  `app_version.dart`, abaixo do APK ja publicado na v0.5.6 (`0.5.6+19`). Com o
  numero de build menor, o Android recusava instalar o APK novo por cima do
  antigo, e a tela de ajustes mostrava a versao errada.
