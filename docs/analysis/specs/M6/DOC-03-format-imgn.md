# DOC-03 — Format natif `.imgn`

- Statut : livré (M6 ; 5 tests `imagin-io/tests/imgn.rs`, tests FFI/Dart, `io_bench` hôte ; limites ci-dessous)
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
  erreurs typées `empty_archive`, `corrupt_archive`, `invalid_tile`, `invalid_archive`,
  `unsupported_schema`, `io_error`.
- Non destructif : oui — les tuiles sont stockées sans perte (DEFLATE) et relues à l'identique ;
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
| `MAJOR` supporté | entier | `1` | Tout autre `MAJOR` est refusé (`unsupported_schema`). |
| `MINOR` supporté | entier | `0` en écriture ; lecture tolérante d'un `MINOR` supérieur | Champs connus `1.0` requis, champs supplémentaires ignorés. |
| Conteneur | ZIP | `zip = 9.9`, feature `deflate` uniquement, ZIP64 si nécessaire | Entrées en chemins relatifs POSIX, horodatage fixe `1980-01-01 00:00:00`, ordre déterministe ; lecture avec `validate_header_consistency()` (RUSTSEC-2026-0548). |
| Taille tuile `.imgnr` | octets | 262 144 exactement | 256 × 256 × 4 octets RGBA8 non prémultipliés, bruts avant DEFLATE ZIP. |
| IDs de calque | chaîne | tout identifiant UTF-8 | Encodé en segment de chemin sûr (`A-Z a-z 0-9 - _` littéraux, reste en `%XX`) ; `..` et traversées refusés. |

### Contenu du conteneur

```
manifest.json                      # manifeste JSON UTF-8 lisible (sérialisation pretty)
layers/<segment>/tiles.json        # index des tuiles raster du calque
layers/<segment>/<tx>_<ty>.imgnr   # tuile brute 256² RGBA8 non prémultipliée (262 144 octets)
masks/<segment>/tiles.json         # index des tuiles de masque bitmap (si présent)
masks/<segment>/<tx>_<ty>.imgnr    # tuile brute de masque
selection/tiles.json               # index de la sélection active (si présente)
selection/<tx>_<ty>.imgnr          # tuile brute de sélection
```

- Toutes les entrées, y compris les `.imgnr`, sont compressées en **DEFLATE**
  (`CompressionMethod::Deflated`) avec un horodatage fixe (`DateTime::default()`).
  Le contenu brut d'un `.imgnr` est exactement la grille d'octets RGBA8 ligne par ligne,
  sans en-tête ni métadonnée.
- Une grille de tuiles est **creuse** : les tuiles absentes de `tiles.json` sont transparentes.
  Les tuiles de bord sont toujours stockées en 256 × 256 (pixels hors document transparents).
- `tiles.json` a la forme réelle suivante (tuiles triées par `TileId`) :

```json
{
  "width": 4000,
  "height": 3000,
  "tiles": [
    { "x": 0, "y": 0, "path": "layers/l-1/0_0.imgnr" }
  ]
}
```

### Manifeste `manifest.json`

Exemple minimal lisible (un calque raster, un réglage, un contrôle) :

```json
{
  "schema_version": "1.0",
  "canvas": {
    "name": "Painted Hills",
    "width": 1920,
    "height": 1080,
    "resolution": 72.0,
    "color_space": "sRGB",
    "bit_depth": 8,
    "seed": 1,
    "dirty": false
  },
  "source_width": 1920,
  "source_height": 1080,
  "layers": [
    {
      "id": "l-1",
      "name": "Image",
      "kind": "raster",
      "opacity": 1.0,
      "blend": "Normal",
      "visible": true,
      "locked": false,
      "has_mask": false,
      "depth": 0,
      "subtitle": "1920 × 1080 px",
      "expanded": true,
      "transform": { "a": 1.0, "b": 0.0, "c": 0.0, "d": 1.0, "e": 0.0, "f": 0.0 },
      "adjustment_instance": null
    }
  ],
  "selected_layer": "l-1",
  "applied_adjustments": [
    {
      "instance_id": "adj-1",
      "info": { "id": "exposure", "name": "Exposition", "category": "Lumière", "summary": "Exposition" },
      "enabled": true
    }
  ],
  "controls": [
    { "owner_id": "adj:adj-1", "control_id": "exposure", "value": { "type": "number", "value": 0.5 } }
  ],
  "crop": null,
  "foreground_color": { "r": 255, "g": 255, "b": 255, "a": 255 },
  "preview_bypass": false,
  "has_selection": false
}
```

| Champ | Type | Contrainte | Remarque |
|---|---|---|---|
| `schema_version` | chaîne | `"1.0"` | Version `MAJOR.MINOR` ; voir règles ci-dessous. |
| `canvas` | objet ou `null` | cohérent avec `layers` | `null` pour une archive sans document. Champs : `name`, `width`, `height`, `resolution` (f32), `color_space`, `bit_depth`, `seed`, `dirty`. |
| `source_width` / `source_height` | entiers | ≥ 0 | Espace des tuiles sources avant recadrage. |
| `layers` | liste | ordre du panneau, haut → bas | Propriétés de `Layer` : identifiant, nom, `kind` (`raster`, `group`, `text`, `adjustment`), opacité, fusion, drapeaux, profondeur, transformation affine `a..f`, instance de réglage. |
| `selected_layer` | chaîne ou `null` | id de calque | Calque sélectionné. |
| `applied_adjustments` | liste | ordre conservé | `{ instance_id, info: { id, name, category, summary }, enabled }`. |
| `controls` | liste | clés `owner_id/control_id` | Chaque entrée `{ owner_id, control_id, value: { type: "number" | "choice", value } }`. |
| `crop` | objet ou `null` | `CropSpec { x, y, width, height, angle_degrees }` | Recadrage non destructif actif. |
| `foreground_color` | objet | `r/g/b/a` dans `0..255` | Couleur d'avant-plan. |
| `preview_bypass` | booléen | — | État avant/après conservé. |
| `has_selection` | booléen | cohérent avec `selection/tiles.json` | La grille de sélection est stockée sous `selection/`. |

## Algorithme / format de référence

Défini par nous, sans parenté avec un format propriétaire ; seuls ZIP (DEFLATE) et JSON
(standards publics) sont utilisés.

1. **Écriture en mémoire (`write_archive`)** :
   - une archive vide (sans document, calques, contenu, sélection, réglages ni contrôles)
     est refusée en `empty_archive` ;
   - construire `manifest.json` par `serde_json::to_vec_pretty` (UTF-8 lisible) depuis
     `SessionArchive` ; les clés de contrôle vides/invalides ou identifiants non encodables
     renvoient `invalid_archive` ;
   - ouvrir un `ZipWriter` et écrire dans l'ordre : `manifest.json`, puis `layers/<segment>/`
     par identifiant trié (`BTreeMap` de `ContentMap::rasters`), chaque grille écrivant ses
     tuiles puis `tiles.json`, puis `masks/<segment>/`, puis `selection/` si présente ;
   - chaque entrée utilise `SimpleFileOptions::default().compression_method(Deflated)
     .last_modified_time(DateTime::default())` : **DEFLATE**, horodatage fixe, ordre
     déterministe.
2. **Lecture (`read_archive`)** :
   - refuser des octets vides (`empty_archive`) ; ouvrir le ZIP (`corrupt_archive` en cas
     d'échec) ; appeler **`zip.validate_header_consistency()`** (RUSTSEC-2026-0548) et
     renvoyer `corrupt_archive` si les en-têtes locaux divergent du répertoire central ;
   - parcourir les entrées : accepter uniquement `manifest.json`, `layers/<segment>/tiles.json`,
     `masks/<segment>/tiles.json`, `selection/tiles.json` et `<tx>_<ty>.imgnr` aux coordonnées
     canoniques ; refuser doublons, chemins absolus, `..`, backslash, segments non canoniques
     ou entrées inattendues (`corrupt_archive`) ;
   - lire `manifest.json` : `schema_version` absente/non textuelle/non `MAJOR.MINOR` →
     `corrupt_archive` ; `MAJOR != 1` → `unsupported_schema` ; JSON invalide ou champ manquant
     → `corrupt_archive` ;
   - reconstruire les calques (`Layer::try_from`, nature inconnue → `corrupt_archive`), les
     réglages, `ControlStore`, recadrage, avant-plan, `has_selection` cohérent avec
     `selection/tiles.json` ;
   - pour chaque grille, lire `tiles.json` (`width`, `height`, `tiles[{x,y,path}]`), vérifier
     coordonnées dans la grille et chemins cohérents, présence de chaque tuile et taille
     exactement 262 144 octets (`invalid_tile`/`corrupt_archive`), puis remplir la `TileGrid`
     creuse ; reconstruire `SessionArchive` (refus `empty_archive` si vide).
3. **Règles de version `MAJOR.MINOR`** :
   - `MAJOR != 1` (y compris `0.x`, `2.0`, `3.0`) : `unsupported_schema` immédiat, sans
     lecture partielle ;
   - `MAJOR = 1`, `MINOR ≥ 0` : lecture des champs connus `1.0` ; les champs inconnus sont
     ignorés par `serde` (les champs requis manquants donnent `corrupt_archive`) ;
   - l'écriture produit toujours `"1.0"` ; aucune migration automatique en M6.
4. **Écriture atomique (`write_archive_file`)** :
   - sérialiser d'abord l'archive complète en mémoire (une erreur ne touche pas la cible) ;
   - créer le répertoire parent si besoin ; créer un fichier temporaire unique dans le même
     répertoire, nom `.<nom>.<pid>.<compteur>.tmp`, ouvert en `create_new` (jusqu'à 64 essais) ;
   - écrire tous les octets, `sync_all()`, fermer ; puis `fs::rename` atomique sur la cible ;
   - en cas d'erreur : supprimer le temporaire et renvoyer `io_error` ; la cible antérieure
     reste intacte ou n'existe pas.
5. **Aller-retour sans perte** : l'égalité `read_archive(write_archive(a)) == a` est
   l'invariant de référence : pixels des tuiles/masques/sélection (octet pour octet), calques,
   réglages, contrôles, recadrage, avant-plan, `preview_bypass`, document (`dirty`, `seed`
   inclus).
6. **Historique et limites M6** :
   - la pile d'historique undo/redo n'est **pas sérialisée** ; à l'ouverture, la session
     crée une pile neuve (entrée « Ouvrir — <nom> ») ; les préférences UI ne sont pas dans
     le `.imgn` ;
   - aucun `thumb.png`, `history.jsonl`, `paths/`, `fonts/manifest.json` ni contenu
     texte/vecteur/police n'est écrit ou lu en M6 ; les tuiles sont RGBA8 8 bits ;
   - `write_archive_file` (temporaire + `sync_all` + `rename`) n'est pas mesuré par
     `io_bench` (mesure en mémoire : écriture 12 MP 190,96 ms, lecture 27,17 ms, 2,88 Mo) ;
     l'enregistrement via SAF n'est pas atomique côté fournisseur ; l'import d'une image
     12 MP reconstruit 192 tuiles via `TileGrid::from_fn` ; le WAL ré-encode l'archive
     complète à chaque commande appliquée.
7. **Erreurs typées** :
   - `empty_archive` : archive vide à l'écriture ou à la lecture ;
   - `corrupt_archive` : ZIP/JSON/index invalide, en-tête ZIP incohérent, chemin refusé,
     entrée dupliquée/manquante, incohérence `has_selection`, nature de calque inconnue ;
   - `unsupported_schema` : `MAJOR != 1` ;
   - `invalid_tile` : taille de tuile ≠ 262 144 octets ou coordonnées hors grille ;
   - `invalid_archive` : état non sérialisable à l'écriture (identifiant vide/invalide,
     clé de contrôle invalide, flottant non fini) ;
   - `io_error` : lecture/écriture/`sync_all`/renommage impossible.

## Cas limites

- Archive vide (`SessionArchive::default()` ou sans contenu) : refusée en `empty_archive`
  à l'écriture comme à la lecture.
- Document 1×1 ou dimensions non multiples de 256 : tuiles de bord complètes 256² avec pixels
  hors canevas transparents.
- Calque sans pixels (groupe, réglage, calque vide) : aucun dossier `layers/<id>/` écrit ;
  il n'a pas de grille indexée.
- Tuile transparente absente de `tiles.json` : transparente à la lecture ; une tuile présente
  de 262 144 octets nuls est valide.
- `has_selection` vrai sans `selection/tiles.json` ou l'inverse : `corrupt_archive`.
- Identifiants de calque avec `/`, `..`, `%`, Unicode : encodés en `%XX` ; segment non
  canonique ou traversée refusé à la lecture.
- Entrée ZIP inattendue, dupliquée, taille `.imgnr` ≠ 262 144 : `corrupt_archive`/`invalid_tile`.
- `schema_version` `"2.0"` ou `"1.0"` avec majeure ≠ 1 : `unsupported_schema` ; `"1.1"` :
  lecture des champs connus si les champs requis sont présents ; `"1"`/`"abc"`/absente :
  `corrupt_archive`.
- Coupure ou erreur disque pendant `write_archive_file` : temporaire éventuellement orphelin,
  cible antérieure intacte ; erreur `io_error`.
- Écriture SAF : pas de `rename` atomique ; octets sérialisés complets puis écrits via le flux.

## Critères d'acceptation

- [x] Aller-retour sans perte pour une archive complète (document, calques, groupe, réglage,
  masques, sélection, recadrage, transformations, contrôles, avant-plan, `preview_bypass`) :
  égalité exacte et tuiles identiques octet pour octet (`aller_retour_complet_sans_perte`).
- [x] Tuiles `.imgnr` de 262 144 octets, compressées en **DEFLATE** (pas `STORE`),
  horodatage fixe, index `tiles.json` cohérent (`manifeste_et_chemins_zip_inspectables`).
- [x] `manifest.json` JSON UTF-8 lisible avec `schema_version`, `canvas`, source, calques,
  `applied_adjustments`, `controls`, `crop`, avant-plan, `preview_bypass`, `has_selection`.
- [x] Écriture atomique : erreur avant `rename` laisse la cible intacte, temporaire supprimé,
  `sync_all` puis `rename` (`ecriture_atomique_et_ecrasement`).
- [x] Version : `MAJOR != 1` refusé en `unsupported_schema` ; archive vide refusée en
  `empty_archive` ; archive corrompue → erreur typée sans panique
  (`erreurs_typees_archive_corrompue`).
- [x] Phrase `zip = 9.9` + `validate_header_consistency()` contre RUSTSEC-2026-0548.
- [ ] Ouverture `.imgn` 12 MP < 1,5 s sur appareil cible et écriture atomique disque
  mesurées sur appareil : non mesuré (hôte en mémoire : lecture 27,17 ms ; écriture 190,96 ms).
- [ ] Historique undo/redo restauré : non livré (exclu du schéma 1.0).
- [x] Aucun format ni structure propriétaire ; aucun libellé de marque.

## Différences assumées

- `.imgn` est un **ZIP autonome** (DEFLATE déterministe à horodatage fixe) avec manifeste
  JSON et tuiles `.imgnr` brutes de 262 144 octets, défini par nous, sans parenté avec `.pxd`
  ni sidecar (DOC-09 HORS). `ARCHITECTURE.md` §8.1 est aligné sur ce format réel.
- Le manifeste M6 ne contient ni `thumb.png`, ni `history.jsonl`, ni `paths/`,
  `fonts/manifest.json` : texte/vecteur/polices relèvent de M7, la reprise après crash est
  portée par le WAL séparé (DOC-04) et l'historique undo n'est pas sérialisé.
- Limites réelles : **pas d'historique undo restauré**, tuiles 8 bits seulement, `write_archive_file`
  non mesuré par `io_bench`, SAF non atomique et non testé sur appareil réel, `.imgn` sans
  vignette, WAL complet coûteux par commande, import 12 MP via `TileGrid::from_fn`, copie
  presse-papiers V1. Aucun libellé ni structure de la référence.

## Adaptations Android

- Enregistrement explicite via SAF (`ACTION_CREATE_DOCUMENT`, MIME `application/x-imgn`,
  titre `<document.name>.imgn`) : l'archive est sérialisée en mémoire puis écrite dans le flux
  `ContentResolver` sur un executor ; sur le stockage interne et dans le WAL, l'écriture
  reste temporaire + `sync_all` + `rename`. L'absence de `rename` atomique SAF est une limite
  de plateforme.
- Ouverture d'un `.imgn` via `pickDocument` ; les octets sont transmis à Rust qui détecte
  l'archive par signature ZIP ou extension et la valide ; un échec laisse l'écran courant
  inchangé. SAF/partage non testés sur appareil réel en M6 (APK debug compilé).

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M6 | Livré et vérifié localement (hôte ; 5 tests `imgn`, tests FFI/Dart ; APK debug compilé ; SAF non testé appareil) | `core/imagin-io/src/imgn.rs` (`IMGN_SCHEMA_VERSION = "1.0"`, `write_archive`/`read_archive`/`write_archive_file`/`read_archive_file`, DEFLATE + `DateTime::default()`, `zip = 9.9`, `validate_header_consistency()`, `empty_archive`/`corrupt_archive`/`invalid_tile`/`invalid_archive`/`unsupported_schema`) ; `core/imagin-app/src/archive.rs` (`SessionArchive`) ; `core/imagin-io/tests/imgn.rs` (5 tests verts) ; `core/imagin-ffi/src/api/engine.rs` (`save_native_document`, `open_document_bytes`) ; test Dart « sauvegarde native .imgn puis réouverture » ; `docs/benchmarks/M6-io.md` §3 (12 MP : 190,96 ms / 27,17 ms, 2,88 Mo, 192 tuiles identiques 50 331 648 o). Limites : pas d'historique undo, pas de vignette, `write_archive_file`/SAF non mesurés/non testés appareil, WAL complet coûteux. |
