# DOC-03 — Format natif `.imgn`

- Statut : implémenté (jalon M6 en cours d'implémentation)
- Domaine : documents
- Cible : MVP
- Jalon : M6

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:save-close — https://support.apple.com/guide/pixelmator-pro/save-close/mac | 2026-12-14 | Guide v5.0 : enregistrement du document au format natif avec ses calques et son état d'édition (reformulé). |
| SRC-02 | G:open-document — https://support.apple.com/guide/pixelmator-pro/open-document/mac | 2026-12-14 | Guide v5.0 : réouverture d'un document natif en restaurant calques, réglages et propriétés (reformulé). |
| SRC-03 | G:sidecar — https://support.apple.com/guide/pixelmator-pro/sidecar/mac | 2026-12-14 | Guide v5.0 : fichiers sidecar associés au modèle de stockage macOS de la référence ; non repris, un `.imgn` est autonome (reformulé). |
| SRC-04 | `docs/ARCHITECTURE.md` §8.1, `docs/PLAN.md` §8 (ADR-0004), `docs/adr/0004-*.md` | 2026-12-14 | Décision : conteneur ZIP versionné `.imgn` avec manifeste JSON lisible et schéma `MAJOR.MINOR`, écriture atomique fichier temporaire + `fsync` + `rename`, refus d'un `MAJOR` inconnu. |
| SRC-05 | `core/imagin-app/src/archive.rs`, `core/imagin-io/src/imgn.rs`, `core/imagin-io/src/lib.rs` | 2026-12-14 | `SessionArchive` complet (document, calques, sélection, contenu, réglages, contrôles, dimensions source, recadrage, sélection, avant-plan, `preview_bypass`), `IMGN_SCHEMA_VERSION = "1.0"`, `write_archive`/`read_archive`/`write_archive_file`/`read_archive_file`, `IoError`. |
| SRC-06 | `core/imagin-core/src/{tree.rs,layer.rs,controls.rs,crop.rs,tile.rs,geom.rs}`, `ui/lib/domain/session.dart` | 2026-12-14 | Structures sérialisées : `Layer` (dont `transform: Affine`, `adjustment_instance`, `has_mask`, `depth`), `AppliedAdjustment`, `ControlStore` (`Number`/`Choice`), `CropSpec`, `TileGrid` 256² RGBA8 creux, `Affine { a, b, c, d, e, f }`, `Rgba8`. |
| SRC-07 | `docs/FEATURES.md` §1 (DOC-03), `docs/PLAN.md` §5 (M6) | 2026-12-14 | Format natif `.imgn` (conteneur ZIP versionné), aller-retour sans perte, historique non sérialisé, polices/texte/vecteur en M7. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Conserver dans un unique fichier `.imgn` autonome, lisible par outillage standard et versionné,
tout l'état d'édition d'un document : canevas, profil, dimensions source, calques, propriétés,
transformations, masques, réglages appliqués, contrôles, recadrage, sélection, couleur
d'avant-plan et état avant/après. Réouvrir ce fichier doit restituer exactement le document
éditable, sans perte de pixel ni de paramètre, et refuser proprement toute archive corrompue
ou d'une version majeure inconnue.

## Comportement attendu

- Entrées : `SessionArchive` (état documentaire complet d'une session, sans historique ni
  préférences UI) ; pour la lecture, octets ou fichier `.imgn`.
- Sorties : archive ZIP lisible et déterministe, ou `SessionArchive` équivalent après lecture ;
  erreurs typées `corrupt_archive`, `unsupported_archive`, `io_error`.
- Non destructif : oui — les tuiles sont stockées brutes sans perte et relues à l'identique ;
  les propriétés de calques (opacité, mode de fusion, visibilité, verrouillage, transformation,
  masque, lien de réglage), les réglages et contrôles, le recadrage et la sélection sont
  conservés tels quels ; l'ouverture d'une archive ne modifie jamais le fichier.
- Interaction avec : journal WAL (chaque trame embarque les octets d'une archive `.imgn`,
  DOC-04), export d'image (DOC-02/03), SAF (PLT-01), historique (non sérialisé, reconstruit
  à l'ouverture), sélection/recadrage M4, profil et réglages M5, texte/vecteur M7.

## Paramètres

### Version et identité du format

| Nom | Type | Valeur | Remarque |
|---|---|---|---|
| Extension | chaîne | `.imgn` | Un seul fichier, aucun sidecar. |
| Type MIME | chaîne | `application/x-imgn` | Utilisé par SAF et le partage Android. |
| `schema_version` | chaîne `MAJOR.MINOR` | `"1.0"` (`IMGN_SCHEMA_VERSION`) | Écrit toujours en `1.0` en M6. |
| `MAJOR` supporté | entier | `1` | Tout autre `MAJOR` est refusé (`unsupported_archive`). |
| `MINOR` supporté | entier | `0` (lecture jusqu'à `1` avec champs inconnus ignorés) | Un `MINOR` supérieur dans le même `MAJOR` est lisible en avant-compatible. |
| Conteneur | ZIP | ZIP classique ou ZIP64 si nécessaire | Entrées nommées en chemins relatifs POSIX, sans `..` ni chemin absolu. |
| Taille manifeste max | octets | 16 Mio | Au-delà : `corrupt_archive`. |
| Taille tuile `.imgnr` | octets | 262 144 exactement | 256 × 256 × 4 octets RGBA8. |
| Taille archive max | octets | 2 Gio (limite de sécurité) | Au-delà : `corrupt_archive`. |
| IDs de calque | chaîne | `[A-Za-z0-9._-]+` | Utilisés dans les chemins `layers/<id>/…` et `masks/<id>/…`. |

### Contenu du conteneur

```
manifest.json                      # manifeste JSON UTF-8 lisible (2 espaces, ordre déterministe)
layers/<layer_id>/tiles.json       # index des tuiles raster du calque
layers/<layer_id>/<tx>_<ty>.imgnr  # tuile brute 256² RGBA8 non prémultipliée (262 144 octets)
masks/<layer_id>/tiles.json        # index des tuiles de masque bitmap (si has_mask)
masks/<layer_id>/<tx>_<ty>.imgnr   # tuile brute de masque (couverture/canal alpha)
selection/tiles.json               # index de la sélection active (si présente)
selection/<tx>_<ty>.imgnr          # tuile brute de sélection (couverture dans le canal R)
thumb.png                          # vignette facultative, non autoritaire, ignorée à la lecture
```

- Les entrées `.imgnr` sont stockées **brutes** (méthode ZIP `STORE`, sans compression) :
  la charge utile de l'entrée est exactement la grille d'octets RGBA8 ligne par ligne, sans
  en-tête ni métadonnée, ce qui garantit un aller-retour octet pour octet et une écriture
  rapide.
- Une grille de tuiles est **creuse** : les tuiles absentes de `tiles.json` sont entièrement
  transparentes, conformément à `TileGrid` M3. Les tuiles de bord sont toujours stockées en
  256 × 256 (pixels hors document transparents, comme dans le modèle).
- `tiles.json` a la forme suivante, tuiles triées par `(y, x)` puis `x` :

```json
{
  "tile_size": 256,
  "format": "rgba8",
  "order": "row-major",
  "tiles": [
    { "x": 0, "y": 0, "file": "0_0.imgnr" },
    { "x": 1, "y": 0, "file": "1_0.imgnr" }
  ]
}
```

### Manifeste `manifest.json`

Exemple minimal lisible (un calque raster, un réglage, un contrôle) :

```json
{
  "schema_version": "1.0",
  "document": {
    "name": "Painted Hills",
    "width": 1920,
    "height": 1080,
    "resolution": 72.0,
    "color_space": "sRGB",
    "bit_depth": 8,
    "dirty": false,
    "seed": 1
  },
  "canvas": { "width": 1920, "height": 1080 },
  "source": { "width": 1920, "height": 1080 },
  "profile": "sRGB",
  "layers": [
    {
      "id": "l-1",
      "name": "Calque 1",
      "kind": "raster",
      "opacity": 1.0,
      "blend": "Normal",
      "visible": true,
      "locked": false,
      "has_mask": false,
      "depth": 0,
      "subtitle": null,
      "expanded": true,
      "transform": { "a": 1.0, "b": 0.0, "c": 0.0, "d": 1.0, "e": 0.0, "f": 0.0 },
      "adjustment_instance": null,
      "raster": "layers/l-1/tiles.json",
      "mask": null
    }
  ],
  "selected_layer": "l-1",
  "applied_adjustments": [
    {
      "instance_id": "adj-1",
      "info": {
        "id": "exposure",
        "name": "Exposition",
        "category": "Lumière",
        "summary": "Exposition"
      },
      "enabled": true
    }
  ],
  "controls": [
    { "owner_id": "adj:adj-1", "control_id": "exposure", "kind": "number", "value": 0.5 }
  ],
  "crop": { "x": 0.0, "y": 0.0, "width": 1920, "height": 1080, "angle_degrees": 0.0 },
  "selection": null,
  "foreground_color": { "r": 255, "g": 255, "b": 255, "a": 255 },
  "preview_bypass": false
}
```

| Champ | Type | Contrainte | Remarque |
|---|---|---|---|
| `schema_version` | chaîne | `"1.0"` | Version `MAJOR.MINOR` ; voir règles ci-dessous. |
| `document` | objet ou `null` | cohérent avec `layers` | `null` pour une archive vide (`SessionArchive::document = None`). Champs `Document` : `name`, `width`, `height`, `resolution` (f32), `color_space`, `bit_depth`, `dirty`, `seed`. |
| `canvas` | objet | `width ≥ 1`, `height ≥ 1` | Dimensions du canevas de sortie effectif (`DocModel.width/height`) ; pour un document non recadré, mêmes valeurs que `document`. |
| `source` | objet | `width ≥ 0`, `height ≥ 0` | `source_width` / `source_height` : espace des tuiles sources avant recadrage. |
| `profile` | chaîne | libellé du catalogue | Profil d'interprétation des tuiles (`document.color_space` / `DocModel.profile`). |
| `layers` | liste | ordre du panneau, haut → bas | Vue aplatie `SessionArchive.layers` ; `depth` porte l'imbrication des groupes (`group`). Types : `raster`, `group`, `text`, `adjustment`. |
| `layers[].transform` | objet | coefficients finis | Affine `a, b, c, d, e, f` (mêmes conventions que `Affine` M4). |
| `layers[].raster` | chaîne ou `null` | chemin fixe `layers/<id>/tiles.json` | Présent si `ContentMap` porte un contenu `Raster` ; `null` sinon (calque vide, groupe, réglage, texte). |
| `layers[].mask` | chaîne ou `null` | chemin fixe `masks/<id>/tiles.json` | Doit être non nul si et seulement si `has_mask` est vrai et le masque présent dans `ContentMap`. |
| `layers[].adjustment_instance` | chaîne ou `null` | instance existante | Lien calque de réglage ↔ `applied_adjustments[].instance_id` (propriétaire `adj:<instance>`). |
| `selected_layer` | chaîne ou `null` | id de calque existant | Calque sélectionné explicitement. |
| `applied_adjustments` | liste | ordre conservé | `{ instance_id, info: { id, name, category, summary }, enabled }`. |
| `controls` | liste | triée par `(owner_id, control_id)` | Chaque entrée `{ owner_id, control_id, kind: "number" | "choice", value }` ; `value` numérique (f64) ou chaîne exacte de choix. |
| `crop` | objet ou `null` | `width/height ≥ 1`, angle fini | `CropSpec { x, y, width, height, angle_degrees }` (f32). |
| `selection` | chaîne ou `null` | `selection/tiles.json` | Présent si `SessionArchive.selection = Some(TileGrid)`. |
| `foreground_color` | objet | composantes `0..255` | `Rgba8 { r, g, b, a }` de la couleur d'avant-plan. |
| `preview_bypass` | booléen | — | État avant/après (ADJ-15) conservé dans l'archive. |

## Algorithme / format de référence

Défini par nous, sans parenté avec un format propriétaire ; seul ZIP et JSON (standards
publics) sont utilisés.

1. **Écriture d'une archive en mémoire (`write_archive`)** :
   - vérifier la cohérence de l'archive : `schema_version = 1`, IDs de calques valides et
     uniques, dimensions non nulles si document présent, références `raster`/`mask`
     cohérentes avec `ContentMap`, `selected_layer` existant ou nul, liens
     `adjustment_instance` ↔ `applied_adjustments` cohérents, valeurs flottantes finies.
     Une archive incohérente renvoie `corrupt_archive` (jamais d'écriture partielle) ;
   - construire `manifest.json` avec une sérialisation JSON UTF-8 lisible (indentation
     2 espaces, ordre des clés fixe, fins de ligne `\n`, aucun BOM). Les flottants `f32`/`f64`
     sont écrits avec la représentation décimale la plus courte qui garantit l'aller-retour
     exact (`serde_json`/ryu) ;
   - pour chaque calque ayant un contenu raster : parcourir `TileGrid` dans l'ordre
     déterministe des `TileId` (`BTreeMap`), écrire `layers/<id>/tiles.json`, puis chaque
     tuile dans `layers/<id>/<tx>_<ty>.imgnr` en méthode `STORE`, charge utile =
     `Tile::pixels()` (256 × 256 × 4 octets RGBA8 non prémultipliés dans le profil du
     document, sans en-tête) ;
   - même procédure pour `masks/<id>/…` (masques bitmap de `ContentMap`) et
     `selection/…` (sélection active), avec la même représentation 256² RGBA8 brute. Le canal
     porteur de la couverture suit le modèle M3/M4 (masque : alpha/couverture ; sélection :
     canal R, pixels hors sélection à 0) ;
   - `thumb.png` est facultatif : s'il est écrit, c'est un PNG de prévisualisation qui n'est
     jamais relu pour reconstruire l'état ; une archive sans vignette est valide ;
   - les entrées du ZIP sont ajoutées dans un ordre fixe (`manifest.json`, calques par id
     croissant, masques par id croissant, sélection), avec dates/tiers fixés pour un contenu
     déterministe (mêmes octets d'entrée ⇒ mêmes octets d'archive, hors métadonnées ZIP
     d'horodatage si le codec en impose).
2. **Lecture (`read_archive`)** :
   - ouvrir le ZIP (échec de structure, CRC ZIP invalide, entrée manquante ou illisible ⇒
     `corrupt_archive`) ; refuser toute entrée dont le nom est absolu ou contient `..`, ainsi
     que les tailles dépassant les limites (manifeste 16 Mio, archive 2 Gio, tuile
     exactement 262 144 octets) ;
   - lire et parser `manifest.json` : JSON invalide, champ obligatoire manquant, type
     incorrect ou valeur hors contrainte ⇒ `corrupt_archive` ;
   - appliquer les règles de version (étape 3) ;
   - reconstruire `Document`, `layers`, `ContentMap`, `applied_adjustments`, `ControlStore`,
     `source_width/height`, `crop`, `selection`, `foreground_color`, `preview_bypass` ;
   - pour chaque référence `raster`/`mask`/`selection`, lire `tiles.json` (index valide,
     `tile_size = 256`, fichiers `tx_ty.imgnr` présents, taille exacte 262 144 octets) et
     remplir le `TileGrid` creux ; une tuile référencée absente ou de mauvaise taille ⇒
     `corrupt_archive` ; une entrée ZIP non référencée est ignorée ;
   - vérifier la cohérence post-lecture (IDs uniques, `has_mask` ↔ masque, liens de réglage) ;
     toute incohérence ⇒ `corrupt_archive`.
3. **Règles de version `MAJOR.MINOR`** :
   - `schema_version` absente, non textuelle ou non conforme à `^[0-9]+\.[0-9]+$` :
     `corrupt_archive` ;
   - `MAJOR != 1` (y compris `MAJOR > 1` ou `MAJOR = 0`) : refus immédiat
     `unsupported_archive`, message indiquant la version rencontrée ; aucune tentative de
     lecture partielle ;
   - `MAJOR = 1` et `MINOR = 0` : lecture nominale ;
   - `MAJOR = 1` et `MINOR > 0` : lecture en avant-compatibilité — les champs inconnus
     supplémentaires sont ignorés, mais une valeur inconnue dans un champ énuméré critique
     (`kind` de calque, `kind` de contrôle, profil) ou une incohérence structurelle renvoie
     `unsupported_archive` plutôt qu'une perte silencieuse ;
   - l'écriture produit toujours `schema_version = "1.0"` ; aucune migration de `MAJOR` n'est
     automatique en M6.
4. **Écriture atomique d'un fichier (`write_archive_file`)** :
   - sérialiser d'abord l'archive complète en mémoire (`write_archive`) ; une erreur de
     sérialisation ne touche pas le fichier cible ;
   - créer un fichier temporaire dans le **même répertoire** que la cible, nom
     `.<nom>.imgn.tmp-<pid>-<compteur>` ouvert en écriture exclusive ;
   - écrire tous les octets, appeler `flush`, puis `sync_all()` (`fsync`) pour forcer les
     données sur le support, fermer le fichier ;
   - renommer atomiquement le temporaire vers le chemin cible (`rename`, remplacement
     atomique sur le même volume), puis synchroniser le répertoire parent (`fsync` du
     dossier) quand la plateforme le permet ;
   - en cas d'erreur à n'importe quelle étape : supprimer le temporaire et renvoyer
     `io_error` ; le fichier cible antérieur reste intact ou n'existe pas ;
   - un fichier cible existant n'est jamais tronqué ni réécrit en place.
5. **Aller-retour sans perte** : l'égalité `read_archive(write_archive(a)) == a`
   (`SessionArchive: PartialEq`) est l'invariant de référence : pixels des tuiles et masques
   (octet pour octet), sélection, propriétés de calques (y compris `f32` et affine
   bit-exact via JSON à précision suffisante), réglages, contrôles, recadrage, avant-plan et
   `preview_bypass`. `doc.dirty` et `doc.seed` sont conservés tels quels dans le manifeste.
6. **Historique et limites M6** :
   - la pile d'historique undo/redo (`DocHistory`) n'est **pas sérialisée** ; à l'ouverture
     d'un `.imgn`, la session crée une pile neuve avec une entrée initiale « Ouvrir —
     <nom> » et un index courant ; les préférences UI (outil actif, zoom, panneaux) ne sont
     pas dans le `.imgn` ;
   - les calques `text` peuvent exister comme métadonnée de pile (type `text`, propriétés
     communes) mais leur contenu texte, leurs polices et les tracés vectoriels ne sont pas
     sérialisés en `1.0` : l'édition texte/vecteur, les polices et leurs références
     (`fonts/manifest.json`, `paths/…`) sont réservés à M7 et feront l'objet d'une extension
     de schéma documentée ; aucune donnée M7 n'est inventée ou perdue silencieusement ;
   - aucun journal `history.jsonl` n'est embarqué dans le `.imgn` en M6 : la reprise après
     crash est portée par le WAL séparé (DOC-04) ; le format `.imgn` reste un état complet
     autonome.
7. **Erreurs typées** :
   - `corrupt_archive` : ZIP/JSON/tuile invalide, CRC, troncature, incohérence, limite
     dépassée, en-tête de version mal formé ;
   - `unsupported_archive` : `MAJOR` inconnu, champ énuméré ou type de calque inconnu dans un
     `MINOR` plus récent ;
   - `io_error` : erreur d'accès fichier (permission, espace disque, renommage impossible,
     répertoire absent), y compris `write_archive_file` et `read_archive_file`.

## Cas limites

- Archive vide (`document = None`, aucun calque, aucune tuile) : `manifest.json` avec
  `document: null`, listes vides, `crop: null`, `selection: null` ; l'aller-retour est exact
  et la réouverture produit une session sans document (comme l'état M2).
- Document 1×1 ou dimensions non multiples de 256 : tuiles de bord complètes 256² avec pixels
  hors canevas transparents ; la lecture restitue la grille sans dépendre de la bordure.
- Calque sans pixels (calque neuf, groupe, réglage, texte) : `raster = null`, aucun dossier
  `layers/<id>/` ; les propriétés restent sérialisées.
- Tuile totalement transparente présente ou absente : une tuile absente est transparente ;
  une tuile présente de 262 144 octets nuls est également valide ; la grille relue est
  équivalente (l'absence de tuile vide peut être normalisée à l'écriture).
- Masque déclaré (`has_mask = true`) sans fichiers `masks/<id>/` ou masque présent sans
  `has_mask` : incohérence ⇒ `corrupt_archive`.
- Sélection contenant des tuiles hors bornes du canevas : conservée telle quelle si les
  fichiers existent (aucun recadrage silencieux de la sélection).
- Flottants `f32`/`f64` (opacité, transformation, contrôle, recadrage, résolution) : écrits
  avec précision d'aller-retour suffisante ; `NaN`/`infini` refusés à l'écriture
  (`corrupt_archive`) et invalides à la lecture.
- Identifiants de calque dupliqués, caractères de chemin (`/`, `..`), entrée ZIP absente,
  taille de tuile différente de 262 144 octets, entrée ZIP dupliquée : `corrupt_archive`.
- `schema_version` `"2.0"` ou `"0.9"` : `unsupported_archive` ; `"1.1"` : lecture
  avant-compatible des champs connus, écriture toujours `"1.0"` ; `"1"` ou `"abc"` :
  `corrupt_archive`.
- Archive ZIP très comprimée (bombe) ou manifeste/archive au-delà des limites : refus
  `corrupt_archive` avant allocation non bornée.
- Coupure de courant ou erreur disque pendant `write_archive_file` : le temporaire reste
  éventuellement orphelin, le fichier cible antérieur est intact ; une réécriture ultérieure
  remplace atomiquement.
- Réécriture d'un `.imgn` vers un chemin SAF (Android) : le flux SAF ne permet pas de
  `rename` atomique ; l'écriture atomique s'applique au stockage local/WAL, l'export SAF
  écrit les octets déjà sérialisés en une passe (voir Adaptations Android et Différences).
- Profil inconnu dans le manifeste : `unsupported_archive` (ou `corrupt_archive` si le champ
  est structurellement invalide) ; aucune assignation silencieuse à sRGB.
- Calque `text` ou propriété persistée par une version M7 : comportement versionné décrit à
  l'étape 3 (lecture des propriétés communes, refus typé si contenu inconnu requis).

## Critères d'acceptation

- [ ] Aller-retour sans perte : pour une archive de référence couvrant plusieurs calques
      raster, groupe, réglage, masques, sélection, recadrage, transformations, contrôles
      (nombre et choix), avant-plan et `preview_bypass`, `read_archive(write_archive(a))`
      est égal à `a` et les tuiles sont identiques octet pour octet (y compris un aller-retour
      fichier `write_archive_file` / `read_archive_file`).
- [ ] Un document importé (image) enregistré en `.imgn` puis rouvert restitue exactement les
      pixels, le profil, la résolution et toutes les propriétés de calques ; un aller-retour
      enchaîné reste stable.
- [ ] Les tuiles `.imgnr` font exactement 262 144 octets, sont stockées sans perte (méthode
      `STORE`), et l'index `tiles.json` est trié et cohérent.
- [ ] `manifest.json` est un JSON UTF-8 lisible, indenté, à clés stables, contenant
      `schema_version`, `canvas`, `source`, `profile`, calques aplatis avec propriétés,
      transformations et références de masques, `applied_adjustments`, `controls`, `crop`,
      `selection`, `foreground_color`, `preview_bypass`.
- [ ] Écriture atomique : une erreur injectée avant le `rename` laisse le fichier cible
      intact (ancien contenu ou absence) et aucun fichier partiel à son emplacement ; le
      temporaire est supprimé ; `fsync` et `rename` sont appelés dans cet ordre.
- [ ] Version : `MAJOR` inconnu (`2.0`, `0.9`) refusé en `unsupported_archive` ; `1.1` lu en
      avant-compatibilité ; version mal formée ou archive corrompue en `corrupt_archive` ;
      aucun panique ni allocation non bornée.
- [ ] Erreurs typées (`corrupt_archive`, `unsupported_archive`, `io_error`) remontées sans
      panique à travers le pont FFI ; une ouverture en échec ne remplace pas la session
      courante.
- [ ] Ouverture d'un `.imgn` 12 MP < 1,5 s sur l'appareil cible ; écriture atomique d'un
      `.imgn` 12 MP mesurée et consignée dans `docs/benchmarks/`.
- [ ] L'export d'image 12 MP reste ≤ 800 ms (DOC-02/03) et l'archive `.imgn` ne sérialise ni
      pile d'historique undo, ni préférences UI, ni données texte/vecteur/polices M7.
- [ ] Aucun format ni structure propriétaire ; aucun libellé de marque dans l'interface.

## Différences assumées

- Le conteneur est un **ZIP autonome** avec manifeste JSON et tuiles `.imgnr` brutes non
  compressées : défini par nous (ADR-0004), sans aucune parenté avec le format propriétaire de
  la référence ni avec son mécanisme de sidecar (DOC-09 classé HORS).
- `ARCHITECTURE.md` §8.1 envisageait initialement des tuiles `.webp` lossless ou `.imgnr` si
  > 16 bits ; en M6 le stockage interne étant RGBA8, nous choisissons **`.imgnr` brut non
  compressé** pour tous les calques : plus simple, plus rapide à écrire et strictement sans
  perte, au prix d'une taille de fichier plus élevée (assumée à ce jalon ; une compression
  sans perte optionnelle pourra être étudiée ultérieurement sans changer le schéma).
- La vignette `thumb.png` est facultative et non autoritaire ; elle n'influence jamais l'état
  relu.
- Le manifeste M6 ne contient pas `paths/`, `fonts/manifest.json` ni `history.jsonl` : le
  texte/vecteur/polices relève de M7 et la reprise après crash du WAL séparé (DOC-04).
- L'historique undo/redo et les préférences d'interface ne sont volontairement pas
  sérialisés : un document rouvert démarre avec une pile d'historique neuve, l'état
  documentaire complet restant restitué.
- La lecture d'un `MINOR` plus récent est tolérante aux champs supplémentaires mais refuse
  les valeurs énumérées inconnues afin de ne jamais ouvrir un document en le dégradant
  silencieusement.
- Le format ne contient aucun libellé ni structure de la référence ; les noms de champs et
  l'organisation des dossiers sont nos propres noms de domaine.

## Adaptations Android

- Enregistrement explicite via SAF (`ACTION_CREATE_DOCUMENT`, MIME `application/x-imgn`,
  titre `<document.name>.imgn`) : l'archive est sérialisée en mémoire/temporaire puis écrite
  dans le flux `ContentResolver` ; sur le stockage interne de l'application et dans le WAL,
  l'écriture reste temporaire + `fsync` + `rename`. L'absence de `rename` atomique dans SAF
  est une limite de la plateforme, documentée pour l'utilisateur en cas d'échec d'écriture.
- L'ouverture d'un `.imgn` se fait par le sélecteur SAF (`pickDocument`), les octets étant
  transmis au cœur Rust qui détecte l'archive par signature/extension et la valide ; un
  échec affiche un toast et laisse l'écran courant inchangé.
- Les opérations de lecture/écriture s'exécutent sur le thread d'E/S (jamais sur le thread
  UI) ; les archives volumineuses affichent un indicateur occupé et sont annulables avant
  écriture si l'utilisateur quitte le dialogue SAF.
- Aucune permission de stockage supplémentaire n'est requise ; cibles tactiles ≥ 48 dp,
  thème sombre par défaut, mode tablette et rotation supportés.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M6 | Contrats posés — implémentation et validation en cours | `core/imagin-app/src/archive.rs` (`SessionArchive`, `Default`, `schema_version = 1`) ; `core/imagin-io/src/imgn.rs` (`IMGN_SCHEMA_VERSION = "1.0"`, `write_archive`, `read_archive`, `write_archive_file`, `read_archive_file`) ; `core/imagin-io/src/lib.rs` (`IoError` stable) ; `core/imagin-core/src/tree.rs` (`ContentMap::rasters/masks`, `TileGrid`) ; `core/imagin-core/src/layer.rs`, `controls.rs`, `crop.rs` ; `docs/ARCHITECTURE.md` §8.1 ; `docs/PLAN.md` §5-6 et §8. Reste à implémenter le codec ZIP/JSON, les tests d'aller-retour exact, l'écriture atomique et les tests de version/corruption. |
