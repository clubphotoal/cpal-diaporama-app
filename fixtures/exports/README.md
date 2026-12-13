# Exports Lightroom de référence

Ce dossier recevra de **vrais exports** de Lightroom Classic faits avec le paramètre prédéfini
« CPAL Diaporama » (plan §4.2, vérifications V-13 et V-14) :

- un export réalisé sous macOS et un sous Windows ;
- Lightroom Classic 15 et 16 ;
- des photos avec titre, sans titre, avec un ou plusieurs auteurs, avec accents et émojis.

Ils serviront aux tests de bout en bout du CLI (`diaporama-cli`) sur chaque système.

En attendant, les tests génèrent des dossiers synthétiques équivalents au moment de
l'exécution (`crates/diaporama-core/tests/common/lightroom_export.rs`) : aucun binaire n'est
versionné.
