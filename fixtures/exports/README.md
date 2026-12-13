# Exports Lightroom de référence

Ce dossier sert à garder **sur votre ordinateur** de vrais exports de Lightroom Classic, faits avec le
paramètre prédéfini « CPAL Diaporama ». Git ignore ses sous-dossiers : ne versionnez jamais ces
photos, qui peuvent contenir des noms et des lieux. Exports utiles :

- un export réalisé sous macOS et un sous Windows ;
- Lightroom Classic 15 et 16 ;
- des photos avec titre, sans titre, avec un ou plusieurs auteurs, avec accents et émojis.

Un seul test les utilise : il lit `fixtures/exports/Diaporama/` et s'ignore lui-même si ce dossier est
absent. Les autres tests génèrent des dossiers synthétiques équivalents au moment de
l'exécution (`crates/diaporama-core/tests/common/lightroom_export.rs`) : aucune photo n'est
versionnée.
