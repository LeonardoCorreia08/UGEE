//! Adaptador de execução do Atari 2600 para o desktop do UGEE.
//!
//! Nesta primeira etapa, o UGEE delega a emulação ao núcleo Stella carregado
//! pelo RetroArch. O código específico do Atari permanece isolado nesta pasta.

mod retroarch;

pub(super) use retroarch::resolve_launch;
