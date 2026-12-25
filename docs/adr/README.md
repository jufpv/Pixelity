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
| 0019 | Sélections en tuiles, masques et cycle de vie du contenu | accepté | M4 |
| 0020 | Moteur de pinceau pur, accumulation par trait et transactions | accepté | M4 |
| 0021 | Recadrage non destructif par spécification affine et transformation libre des calques | accepté | M4 |
| 0022 | Espace de travail linéaire sRGB D65, profils ICC purs et lcms2 en validation | accepté | M5 |
| 0023 | Moteur de réglages pur et calques de réglage non destructifs | accepté | M5 |
| 0024 | Aperçu temps réel des réglages, avant/après, histogramme et presets | accepté | M5 |
| 0025 | Codecs images, métadonnées et HEIC : `image` épinglé, `heif-oxide` et `kamadak-exif` | accepté | M6 |
| 0026 | Format natif `.imgn` : conteneur ZIP64 versionné, tuiles brutes `.imgnr` | accepté | M6 |
| 0027 | Autosave WAL, port `DocumentJournal` et reprise après crash | accepté | M6 |
| 0028 | SAF, partage Android et échange d'octets Flutter par canal natif | accepté | M6 |
| 0029 | Modèle vectoriel pur et rastérisation CPU par assets | accepté | M7 |
| 0030 | Texte : `cosmic-text` + `swash`, polices OFL embarquées et rasterisation par tuile | accepté | M7 |
| 0031 | Styles de calque non destructifs : contour, ombres portées et remplissage | accepté | M7 |
| 0032 | Édition de nœuds côté Flutter, cibles 60 fps et opérations booléennes `i_overlay` | accepté | M7 |
| 0033 | M8 : retouche classique déterministe, effets CPU purs et ML optionnel en M11 | accepté | M8 |
| 0034 | Rendu GPU `wgpu` du viewport et chemin zéro-copie Android | proposé | M9 |
| 0035 | Exception `unsafe` confinée à l'adaptateur JNI/NDK de surface Android | accepté | M9 |
| 0036 | Format natif `.pixelity` et convertisseur PSD | accepté — partiellement mis en œuvre (convertisseur PSD non démarré) | Phase 1.5 / 2 |
| 0037 | Convertisseur d'import PSD → `.pixelity` et politique de conversion destructive | accepté — en attente d'implémentation (gate « Go convertisseur ») | Phase 1.5 / 3 |

Cycle de vie : `proposé` → `accepté` → (`remplacé par NNNN` | `déprécié`).
Un ADR accepté n'est jamais réécrit : une nouvelle décision crée un nouvel ADR.
