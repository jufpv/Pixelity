# ADR-0026 — Format natif `.imgn` : conteneur ZIP64 versionné, tuiles brutes `.imgnr`

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur, entrées/sorties
- **Jalon** : M6

## Contexte

`docs/PLAN.md` §5 (M6) et l'ADR-0004 de cadrage retiennent un « conteneur ZIP +
manifeste JSON versionné (`.imgn`), jamais `.pxd` ». `docs/ARCHITECTURE.md`
§8.1 esquisse l'organisation `manifest.json`, `layers/<id>/tiles.json`,
tuiles compressées et éventuel `history.jsonl`. `docs/FEATURES.md` porte
`DOC-03` (enregistrer / enregistrer sous au format natif) et exclut toute
parenté avec `.pxd` (`DOC-09` sidecar hors périmètre).

Le contrat de base M6 existe déjà : `pixelity-app::SessionArchive` (champs
`schema_version`, `document`, `layers`, `selected_layer`, `content`,
`applied_adjustments`, `controls`, `source_width`, `source_height`, `crop`,
`selection`, `foreground_color`, `preview_bypass`), et `pixelity-io::imgn` expose
`IMGN_SCHEMA_VERSION = "1.0"`, `write_archive`, `read_archive`,
`write_archive_file`, `read_archive_file`. Le contenu raster est stocké en
tuiles 256² `Rgba8` **non prémultipliées**, pleines même aux bords (pixels hors
document transparents), indexées de façon creuse par `TileGrid`.

Contraintes :

- **aller-retour sans perte** : les pixels, l'alpha, les calques, masques,
  réglages, contrôles, recadrage, sélection et profil doivent être restaurés à
  l'identique, sans passer par un encodage avec perte ni par une conversion
  colorimétrique implicite ;
- conteneur **lisible et outillable** (`unzip`, JSON), sans format obscur ni
  rétro-ingénierie d'un format propriétaire ;
- **versionné** : version de schéma `MAJOR.MINOR`, migration explicite et refus
  d'un `MAJOR` inconnu ;
- écriture **atomique** sur disque pour ne jamais laisser un fichier de
  document tronqué après un crash ou une erreur d'E/S ;
- graphe de dépendances permissif (`zip`, `serde`, `serde_json`, `sha2`
  éventuellement en contrôle d'intégrité), pas de `unsafe` dans `pixelity-io` ;
- le format `.imgn` ne doit rien emprunter au format `.pxd` (aucune lecture,
  écriture, structure ou vocabulaire).

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Tuiles WebP lossless dans ZIP (esquisse ARCHITECTURE §8.1) | fichiers plus compacts, format standard lisible | dépendance d'encodage/décodage WebP supplémentaire, aller-retour WebP lossless à surveiller (alpha/prémultiplication), plus lent qu'une copie brute sur 12 MP, ambiguïté 8/16 bits | moyen (fidélité et coût) |
| B — Tuiles brutes `.imgnr` RGBA8 dans ZIP avec déflate | copie exacte octet pour octet, aucune dépendance d'encodeur image, très simple et déterministe, déflate compresse bien les zones transparentes et répétitives, diagnostic immédiat | fichiers plus volumineux sur photos très détaillées qu'un lossless image, I/O disque plus lourdes | faible |
| C — Format binaire unique maison (en-tête + blocs) | contrôle total, pas de surcharge ZIP | outillage externe nul, parseur et écriture à écrire/faire, risques de bugs de sérialisation, incompatible avec l'ADR-0004 | élevé |
| D — Format propriétaire `.pxd` ou imitation | aucune | interdit par le protocole clean-room et le plan | inacceptable |

## Décision

**Option B** : `.imgn` est une archive **ZIP** (crate `zip = 9.9`,
`default-features = false`, feature `deflate` uniquement, ZIP64 si nécessaire)
contenant un `manifest.json` lisible, des tuiles brutes `.imgnr` et des index
`tiles.json`. Toutes les entrées sont compressées en **DEFLATE** avec un
horodatage fixe (`1980-01-01 00:00:00`) et un ordre d'écriture déterministe ;
la lecture appelle `zip.validate_header_consistency()` (RUSTSEC-2026-0548)
avant de lire les entrées. L'écriture et la lecture passent par
`pixelity_io::imgn` et ne dépendent pas de `pixelity-ffi`.

### Version de schéma

- `IMGN_SCHEMA_VERSION = "1.0"` est écrit dans `manifest.json` sous
  `schema_version` : chaîne `"MAJOR.MINOR"`.
- À la lecture, un `MAJOR` différent de `1` est **refusé** avec une erreur
  typée (`unsupported_schema`), sans tentative d'interprétation ni
  panique. Un `MINOR` supérieur est accepté tant que les champs requis de la
  version `1.0` sont présents ; les champs inconnus sont ignorés (une version
  ultérieure pourra les exploiter). Un champ requis absent, un JSON invalide ou
  une archive corrompue/vide donne `corrupt_archive`, `invalid_tile`,
  `invalid_archive` ou `empty_archive` selon le point d'entrée.
- Toute évolution incompatible incrémente `MAJOR` et fournit une migration
  explicite ; toute évolution additive incrémente `MINOR`. L'écriture reste en
  `1.0` en M6.

### Contenu de l'archive

```
manifest.json                 # schéma 1.0, document, arbre de calques, réglages,
                              # contrôles, recadrage, profil, options de vue
layers/<id>/tiles.json        # index des tuiles présentes du calque <id>
layers/<id>/<tx>_<ty>.imgnr   # tuiles brutes 256² RGBA8 non prémultipliées
masks/<id>/tiles.json         # index des tuiles du masque bitmap du calque <id>
masks/<id>/<tx>_<ty>.imgnr    # tuiles du masque
selection/tiles.json          # index de la sélection active (si présente)
selection/<tx>_<ty>.imgnr     # tuiles de couverture de sélection
```

- **`manifest.json`** est un JSON lisible (UTF-8, clés stables) contenant
  `schema_version`, les métadonnées du document (`name`, `width`, `height`,
  `resolution`, `color_space`, `bit_depth`, `seed`), l'arbre de calques
  (`layers` : identifiants, noms, types, drapeaux, opacité, fusion,
  transformation, parenté/ordre), le calque sélectionné (`selected_layer`),
  les réglages appliqués et contrôles (`applied_adjustments`, `controls`), la
  géométrie source (`source_width`, `source_height`), le recadrage non
  destructif (`crop`, `Option<CropSpec>`), la couleur d'avant-plan et le
  drapeau `preview_bypass`. Le profil est porté par `document.color_space`
  (libellé du catalogue M5) ; aucune conversion de pixels n'est effectuée à
  l'enregistrement.
- **`tiles.json`** décrit la `TileGrid` : dimensions de la grille, côté de
  tuile `256`, et liste triée des tuiles présentes `{ "x": tx, "y": ty,
  "file": "<tx>_<ty>.imgnr" }`. Une tuile absente signifie transparente
  (grille creuse), ce qui rend l'écriture et la lecture inverses exactes.
- **`.imgnr`** est un fichier **brut sans en-tête** de exactement
  `256 × 256 × 4 = 262 144` octets : pixels `RGBA8` ligne par ligne, ordre
  haut-gauche → bas-droite, **non prémultipliés**, sans perte ni
  rééchantillonnage ; les bords hors document sont transparents. Les tuiles
  sont stockées avec le mode **deflate** ZIP (ZIP64 si nécessaire pour les
  archives ou entrées dépassant les limites ZIP classiques).
- **Masques et sélection** utilisent la même représentation en `TileGrid`
  (couverture 8 bits dans le canal rouge, `g = b`, alpha cohérent) et le même
  format de tuile `.imgnr` ; la sélection active est restaurée dans l'état et
  l'historique de la session.
- Les calques sans contenu raster n'ont pas de répertoire `layers/<id>/` ; les
  entrées sont écrites dans un ordre déterministe (identifiants triés, tuiles
  triées par colonne puis ligne) afin que deux archives du même état soient
  comparables.
- **Exclus de l'archive en M6** : la pile d'historique undo/redo (`DocHistory`,
  `history.jsonl`), les préférences d'interface, la vignette `thumb.png`, les
  polices et les nœuds vecteur/texte (hors périmètre M7). À la réouverture,
  une session repart avec un historique neuf (entrée d'ouverture) ; les
  commandes annulables ne sont pas sérialisées. Aucun `history.jsonl` n'est
  écrit ni lu en M6.
- **Aucune parenté `.pxd`** : le format ne lit, n'écrit et n'imite aucun champ
  du format propriétaire ; il est défini intégralement par le présent ADR et
  le code de `pixelity-io::imgn`.

### Écriture atomique et lecture

- `write_archive_file(path, archive)` écrit dans un fichier temporaire situé
  dans le **même répertoire** que la cible, écrit l'archive ZIP, appelle
  `flush`/`sync_all` sur le fichier temporaire, puis `rename` atomique vers la
  cible (avec synchronisation du répertoire parent lorsque la plateforme le
  permet). En cas d'erreur, le temporaire est supprimé et la cible existante
  reste intacte. `write_archive` retourne les mêmes octets en mémoire pour
  l'export/partage et les tests.
- `read_archive` / `read_archive_file` vérifient la structure ZIP, lisent
  `manifest.json`, contrôlent `schema_version`, valident les chemins (pas
  d'évasion `..`), les dimensions et la longueur exacte de chaque `.imgnr`,
  reconstruisent les `TileGrid` et retournent un `SessionArchive` complet.
  Toute anomalie produit une erreur typée stable, jamais un panic.

## Conséquences

- Positives :
  - aller-retour **exact octet pour octet** des pixels RGBA8 et de l'alpha,
    sans dépendance à un encodeur image et sans conversion de profil ;
  - conteneur standard ZIP64 ouvrable avec les outils usuels, manifeste JSON
    lisible et diffable, index de tuiles explicites ;
  - écriture atomique qui préserve le fichier précédent en cas de crash ou
    d'erreur disque ;
  - versionnement clair et refus déterministe des archives de `MAJOR` inconnu ;
  - aucun lien avec `.pxd`, conforme au protocole clean-room.
- Négatives / dette assumée :
  - taille des `.imgn` supérieure à une compression WebP lossless sur les
    photos très détaillées ; le déflate ZIP reste correct sur les zones
    transparentes et les aplats ;
  - compresser/décompresser une archive 12 MP coûte du CPU et de la mémoire à
    chaque enregistrement (surtout couplé au WAL, ADR-0027) : ≈ 191 ms hôte en
    écriture et ≈ 27 ms en lecture pour 192 tuiles, avant disque ;
  - l'historique undo/redo n'est pas restauré après fermeture/réouverture (pas
    de `history.jsonl`, pile neuve à l'ouverture) ;
  - pas de tuiles 16 bits ni de vignette `thumb.png`, ni de calques
    vecteur/texte/styles en M6 ; PSD, PDF et SVG sont différés (V2) ;
  - toutes les entrées (y compris `.imgnr`) sont compressées en DEFLATE avec
    `zip = 9.9` et `validate_header_consistency()` (RUSTSEC-2026-0548), pas en
    `STORE` ; `write_archive_file` (temporaire + `fsync` + `rename`) n'est pas
    mesuré par `io_bench` (mesure en mémoire uniquement) ; l'import d'une image
    12 MP passe par `TileGrid::from_fn` (192 tuiles) ;
  - pas de contrôle d'intégrité cryptographique ni de signature dans la
    version `1.0` (ZIP/CRC32 assurent la détection de corruption locale).
- Impacts : `pixelity-app` (`SessionArchive`), `pixelity-io` (`imgn.rs`,
  dépendances `zip`, `serde`, `serde_json`), `pixelity-ffi` (export/ouverture
  `.imgn`), tests de round-trip, de version, d'atomicité et de corruption,
  budgets d'ouverture/export (PLAN §6), licence (`zip` MIT, `serde`/
  `serde_json` MIT/Apache-2.0, compatibles `deny.toml`).

## Réversibilité

Coût **faible à moyen**. Le format est isolé dans `pixelity-io::imgn` et le
modèle intermédiaire est `SessionArchive`, indépendant du conteneur. On peut :

- remplacer le mode de stockage des tuiles (par exemple WebP lossless ou zstd
  dans une révision `1.1`) en le signalant dans `manifest.json` et en gardant
  la lecture des `.imgnr` de la `1.0` ;
- ajouter des champs ou entrées (vignette, styles, nœuds texte/vecteur,
  historique) en `MINOR` avec champs inconnus ignorés ;
- changer d'outil de compression ZIP sans toucher au manifeste ni au contrat
  FFI ;
- passer à une migration explicite `1.x → 2.0` si une rupture de structure
  devient nécessaire.

Conditions de révision : taille des `.imgn` jugée excessive sur le corpus
réel, dépassement des budgets d'écriture/lecture, besoin de tuiles 16 bits ou
flottantes, de styles/vecteurs/texte (M7/M8) ou de versions antérieures
(`DOC-08`). Le retour en arrière consiste à remplacer le contenu des tuiles ou
le conteneur dans `imgn.rs` tout en conservant `SessionArchive` et les tests de
non-régression d'aller-retour.

## Références

- `docs/PLAN.md` §5 (M6), §6, §8 (ADR fondateur 0004)
- `docs/ARCHITECTURE.md` §3.1 (tuiles et `ContentMap`), §8.1
- `docs/FEATURES.md` `DOC-03`, `DOC-09`, `DOC-12` à `DOC-14`
- `core/pixelity-app/src/archive.rs`, `core/pixelity-io/src/imgn.rs`,
  `core/pixelity-core/src/tile.rs`
- ADR-0007 (tuiles 256² et COW), ADR-0017 (historique non sérialisé en M5),
  ADR-0022 (profil du document), ADR-0025 (codecs), ADR-0027 (WAL et reprise)
- `docs/clean-room/JOURNAL-M6.md`
