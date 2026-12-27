# Captures d'écran

Rendus de **notre** interface, produits par notre code via les tests golden. Ils documentent
l'état de l'UI et peuvent être versionnés (aucun asset tiers).

Regénération :

```bash
cd ui
PIXELITY_SCREENSHOTS=1 flutter test --update-goldens test/screenshots_test.dart
```

| Fichier | Vue |
|---|---|
| `01-accueil.png` | écran Documents (téléphone 430 × 900) |
| `02-editeur-large.png` | éditeur complet (1360 × 860) |
| `03-editeur-phone.png` | éditeur seul (430 × 900) |
| `04-reglages.png` | panneau Réglages |
| `05-effets.png` | navigateur d'effets |
| `06-couleur.png` | sélecteur de couleur |

Les visuels destinés à la fiche Google Play (icône 512×512, bannière 1024×500 et captures
téléphone 1080×1920) sont dans [`../../website/play/`](../../website/play/).

Les tests sont désactivés par défaut (`PIXELITY_SCREENSHOTS=1` pour les activer) afin de ne pas
réécrire le dépôt pendant une exécution de CI.
