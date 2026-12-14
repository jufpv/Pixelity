# ADR — index

| Numéro | Titre | Statut | Jalon |
|---|---|---|---|
| 0001 | Pont Rust ↔ Flutter : `flutter_rust_bridge` v2 | accepté | M2 |
| 0002 | Stratégie de rendu : CPU déterministe + GPU viewport | proposé | M0 |
| 0003 | Modèle couleur : linéaire f32 prémultiplié, ICC `lcms2` | proposé | M0 |
| 0004 | Format natif `.imgn` : conteneur ZIP versionné | proposé | M0 |
| 0005 | ML : ONNX Runtime Mobile, modèles optionnels | proposé | M0 |
| 0006 | Texte : `cosmic-text` + `swash` | à écrire | M7 |
| 0007 | Tuiles 256² + cache LRU + dirty-rect | accepté | M3 |
| 0008 | Interface complète avant le moteur, session locale derrière un contrat | accepté | M1 |
| 0009 | Panneaux flottants en verre au-dessus d'un canevas plein cadre | accepté | M1 |
| 0010 | En-tête bord à bord (barre d'état incluse) et suppression du dock | accepté | M1 |
| 0011 | Barre contextuelle intégrée à l'en-tête, bords francs | accepté | M1 |
| 0012 | Réglages d'outil en volet flottant, en-tête à une rangée | accepté | M1 |
| 0013 | Réglages d'outil en colonne verticale, badge document supprimé | accepté | M1 |
| 0014 | Panneau flottant unique à droite (calques inclus) | accepté | M1 |
| 0015 | Zoom dynamique dans l'en-tête, pastille du canevas supprimée | accepté | M1 |
| 0016 | Acteur de session : propriétaire unique, canal FIFO, instantanés coalescés | accepté | M2 |
| 0017 | Historique par instantanés COW et gestes coalescés | accepté | M3 |
| 0018 | Modèle de rendu dérivé de la vue aplatie | accepté | M3 |

Cycle de vie : `proposé` → `accepté` → (`remplacé par NNNN` | `déprécié`).
Un ADR accepté n'est jamais réécrit : une nouvelle décision crée un nouvel ADR.
