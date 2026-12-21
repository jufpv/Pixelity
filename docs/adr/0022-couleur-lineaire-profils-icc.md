# ADR-0022 — Espace de travail linéaire sRGB D65, profils ICC purs et lcms2 en validation

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur, rendu et colour management
- **Jalon** : M5

## Contexte

`docs/PLAN.md` §5 (M5) demande un « espace de travail linéaire, profils ICC (sRGB, Display P3,
Adobe RGB), conversion via `lcms2` » et fixe comme critère de porte un ΔE00 moyen ≤ 1,0 et
maximal ≤ 3,0 sur le corpus (§7.1). `docs/FEATURES.md` ajoute `CLR-01` (profils ICC),
`CLR-02` (changement de profil), `CLR-03` (profondeur 8/16 bits, interne `f32`), `CLR-04`
(espace de travail linéaire) et `DOC-01` (profil à la création du document). Le catalogue UI
expose cinq profils : `sRGB`, `Display P3`, `Adobe RGB`, `ProPhoto RGB` et `Niveaux de gris`.

En M3/M4, les tuiles stockent des pixels `Rgba8` non prémultipliés et le compositeur les
convertit en linéaire prémultiplié `f32` selon l'hypothèse sRGB implicite (`pixelity_core::color`).
Le document ne porte qu'une chaîne `color_space` informative : le moteur ne sait pas encore
interpréter une tuile Display P3 ou Adobe RGB, ni changer de profil sans toucher aux pixels.
`pixelity-color` n'est encore qu'un squelette et aucune dépendance `lcms2` n'est déclarée.

Contraintes :

- `pixelity-core` reste pur, sans OS, sans FS, sans horloge et déterministe (règles de dépendance
  de `docs/ARCHITECTURE.md` §1) ; le chemin chaud de composition par tuile ne doit pas appeler
  une bibliothèque C ni effectuer d'allocation par pixel ;
- les tuiles et goldens M3/M4 sRGB doivent rester pixel-exacts : le chemin sRGB existant
  (tables `u8 → f32` et `f32 → u8`) ne doit pas dériver ;
- `lcms2` est la référence ICC imposée par le plan et l'ADR-0003 ; il doit rester cantonné à
  l'adaptateur `pixelity-color`, derrière le port `ColorEngine` de `pixelity-app` ;
- le changement de profil doit être non destructif et réversible par l'historique (ADR-0017) ;
- l'affichage et l'export par défaut produisent une frame sRGB 8 bits ; les valeurs hors gamut
  sRGB doivent être ramenées de façon déterministe, sans panique ;
- la licence de `lcms2` (MIT) doit rester compatible avec `cargo deny`.

Deux stratégies s'opposent : mettre toute la gestion colorimétrique dans `lcms2` au moment du
rendu, précalculer des tables de conversion par profil, ou garder des mathématiques pures dans
le cœur et n'utiliser `lcms2` que pour générer des profils ICC, convertir des images hors du
chemin de rendu et valider le moteur.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Tout `lcms2` dans le rendu (décodage de chaque tuile via transformée ICC) | fidélité ICC maximale, moins de constantes à maintenir | appel C et transformée par pixel/tuile dans le chemin chaud, dépendance de `core` ou port asynchrone incompatible avec `compose_tile` pur, déterminisme et performance difficiles à garantir, goldens dépendants de la version de lcms2 | élevé (performance et pureté) |
| B — Tables LUT 3D précalculées par profil et par transfert | rapide (interpolation d'une table), centralisé dans l'adaptateur | volume mémoire (plusieurs tables de 33³ ou 65³ entrées), perte de précision dans les dégradés et aux frontières, désalignement avec les primaires exactes, tables à régénérer à chaque évolution | moyen (précision ΔE) |
| C — Matrices 3×3 + transferts purs dans `pixelity-core::color`, `lcms2` dans `pixelity-color` pour générer les ICC, convertir des images et servir de référence | chemin chaud déterministe, sans allocation ni dépendance C, formules explicites et testables, sRGB exact inchangé, lcms2 cantonné au port et aux tests de validation | les formules doivent reproduire la convention ICC à ±tolérance ΔE, les conversions hors sRGB/16 bits restent à la charge de l'adaptateur | faible |
| D — Attendre l'import ICC de M6 et ne gérer que sRGB en M5 | aucun nouveau code couleur | ne satisfait ni `CLR-01/02` ni le DoD M5 | inacceptable |

## Décision

**Option C** : l'espace de travail du moteur est **linéaire sRGB D65 `f32` prémultiplié** ; les
profils sont décrits dans `pixelity-core::color` par des primaires, un point blanc, une adaptation
chromatique et des transferts purs ; `pixelity-color` s'appuie sur `lcms2` pour produire les
profils ICC, convertir des images et valider les conversions.

### Espace de travail et `ColorProfile`

- Tous les calculs de composition, de mélange et de réglage restent en `LinRgba` (`r, g, b`
  prémultipliés, `a`), dans l'espace linéaire sRGB **D65**. Le stockage des tuiles demeure
  `Rgba8` non prémultiplié, encodé dans le **profil du document** (`doc.profile`).
- `ColorProfile` expose cinq variantes, dans l'ordre du catalogue UI, avec libellé et parsing
  tolérant (`ColorProfile::ALL`, `label`, `parse_label`) :
  `Srgb` (sRGB IEC 61966-2-1), `DisplayP3` (Display P3), `AdobeRgb` (Adobe RGB 1998),
  `ProPhotoRgb` (ProPhoto RGB) et `Gray` (Niveaux de gris).
- Chaque profil est défini par des constantes pures dans `pixelity-core::color` :

| Profil | Primaires (R, V, B) | Blanc | Transfert |
|---|---|---|---|
| sRGB | (0,640 ; 0,330), (0,300 ; 0,600), (0,150 ; 0,060) | D65 | sRGB : `x/12,92` si `x ≤ 0,04045`, sinon `((x+0,055)/1,055)^2,4` |
| Display P3 | (0,680 ; 0,320), (0,265 ; 0,690), (0,150 ; 0,060) | D65 | transfert sRGB |
| Adobe RGB | (0,640 ; 0,330), (0,210 ; 0,710), (0,150 ; 0,060) | D65 | gamma 563/256 (`x^2,19921875`) |
| ProPhoto RGB | ROMM : (0,7347 ; 0,2653), (0,1596 ; 0,8404), (0,0366 ; 0,0001) | D50 | gamma 1,8, adaptation Bradford D50 → D65 |
| Niveaux de gris | luminance Rec. 709 (0,2126 ; 0,7152 ; 0,0722) | D65 | transfert sRGB, luminance répliquée sur R = V = B |

- Les méthodes `decode_rgb_to_linear_srgb` et `encode_rgb_from_linear_srgb` composent la
  linéarisation, la matrice primaires → XYZ (adaptée en Bradford vers D65 pour ProPhoto), puis
  la matrice XYZ → linéaire sRGB ; l'encodage suit le chemin inverse. `to_linear_premultiplied`
  et `from_linear_premultiplied` appliquent ces conversions pixel par pixel : alpha droit →
  alpha `f32`, multiplication des composantes par l'alpha après décodage, division protégée puis
  prémultiplication à l'encodage. Les valeurs sont bornées à `[0, 1]` ; un alpha nul reste
  exactement transparent.
- Le profil `Srgb` et le profil par défaut d'un document M3/M4 empruntent exactement les tables
  déterministes existantes de `pixelity-core::color` : aucun golden M3/M4 ne change.
- Le compositeur lit `DocModel.profile` (`ColorProfile`) et interprète chaque pixel de tuile
  avec ce profil avant la composition linéaire prémultipliée ; il compose ensuite les calques
  et les réglages (ADR-0023), puis encode la frame en **sRGB 8 bits** pour le viewport, les
  goldens et l'export par défaut. Les valeurs hors gamut sRGB sont écrêtées canal par canal ;
  ce comportement est documenté et testé (ProPhoto/Adobe RGB larges).

### Adaptateur `pixelity-color` et validation

- `pixelity-color` déclare la dépendance `lcms2` et implémente le port `ColorEngine` :
  - **génération** des profils ICC 8 bits pour chaque `ColorProfile` (primaires, blanc,
    TRC/transfert, profil gris), exposés sous forme d'octets ;
  - **conversion** d'images RGBA8 d'un profil vers un autre (intention relative colorimétrique
    avec compensation du point noir) pour l'import/export et les tests ; cette conversion n'est
    jamais appelée par `compose_tile` ;
  - **référence de validation** : les tests comparent les conversions pures de
    `pixelity-core::color` aux transformées `lcms2` sur des mires synthétiques (primaire, gris,
    dégradés, couleurs saturées, alpha) et sur le corpus de 20 documents (§7.1). Le seuil
    retenu est **ΔE00 moyen ≤ 1,0 et maximal ≤ 3,0** ; un dépassement fait échouer le test de
    porte et ouvre un ticket avec la recette minimale.
- `pixelity-core` ne connaît ni `lcms2` ni les octets ICC : toute dépendance ICC reste dans
  `pixelity-color` ; `pixelity-color` conserve `#![forbid(unsafe_code)]` et le workspace continue
  de passer `cargo deny check licenses`.
- Le calcul ΔE00 utilisé pour la validation est celui d'`pixelity_core::metrics` ; les tests
  vérifient aussi l'identité sRGB, l'aller-retour linéaire/encodé, le gris et l'alpha nul.

### Changement de profil non destructif

- Le profil du document est une **métadonnée d'interprétation** stockée dans `SessionState`
  et dans `HistoryState` (ADR-0017), exposée dans `DocumentDto.color_space` (libellé
  canonique) et modifiable par la commande typée `SetDocumentProfile` / `setDocumentProfile`.
- Changer de profil ne réécrit, ne convertit ni ne rééchantillonne aucune tuile : le rendu
  invalide tout le canevas (`render_revision` + dirty plein canvas, ADR-0024) et réinterprète
  les tuiles existantes avec le nouveau profil. C'est une **assignation** non destructive ;
  une conversion destructive de pixels n'est pas proposée en M5.
- L'opération crée une entrée d'historique ; annuler/rétablir restaure exactement le profil
  précédent et le rendu associé. Un profil inconnu est refusé par une erreur typée ou ramené à
  sRGB à la création selon le point d'entrée, sans panique.

## Conséquences

- Positives :
  - chemin de rendu pur, déterministe et rapide (matrices 3×3 + transferts, tables sRGB
    existantes) sans dépendance C dans `pixelity-core` ;
  - un seul espace de travail linéaire sRGB D65 pour la composition, les réglages et les
    goldens, indépendant du profil de stockage ;
  - `lcms2` fournit les profils ICC réels et une référence indépendante pour tenir le seuil
    ΔE00 du plan ;
  - changement de profil réversible, sans perte ni recopie de tuiles ;
  - aucun golden M3/M4 modifié grâce au chemin sRGB exact conservé.
- Négatives / dette assumée :
  - la frame sRGB 8 bits écrête les couleurs hors gamut sRGB de Display P3, Adobe RGB et
    ProPhoto RGB ; l'affichage grand gamut (P3 écran) et les exports 16 bits/ICC restent en
    M6/M9 ;
  - `Gray` perd la chroma dès l'interprétation et réplique la luminance sur trois canaux ;
  - les conversions pures sont approchées par rapport aux transformées ICC complètes (courbes,
    intentions) ; l'égalité bit à bit avec `lcms2` n'est pas visée, seule la tolérance ΔE00
    l'est ;
  - les profils ICC personnalisés importés (hors cinq profils du catalogue) ne sont pas gérés
    en M5 ; ils relèvent du décodage ICC de M6.
- Impacts :
  - `pixelity-core` : `color` (profils, matrices, transferts, tests), `tree` (`DocModel.profile`),
    `render` (décodage selon le profil, encodage sRGB), `metrics` (ΔE00 de validation) ;
  - `pixelity-color` : dépendance `lcms2`, génération ICC, conversion, tests de référence ;
  - `pixelity-app` : profil dans l'état/instantané/historique, commande `SetDocumentProfile`,
    dirty plein canevas ;
  - `pixelity-ffi` : commande `setDocumentProfile`, champ profil du snapshot, `API_VERSION`
    0.5.0 (ADR-0024) ;
  - tests : conversions par profil, identités sRGB, alpha, comparaison `lcms2` sur mires et
    corpus (ΔE00 moyen ≤ 1,0, max ≤ 3,0), non-régression des goldens M3/M4, undo du profil.
- Licence : `lcms2` (MIT) compatible ; à consigner dans `cargo deny`.

## Réversibilité

Coût **faible à moyen**. `ColorProfile`, les matrices et les transferts sont des valeurs
pures et isolées dans `pixelity-core::color` ; le port `ColorEngine` isole `lcms2`. On peut :

- remplacer les matrices pures par une transformée `lcms2` ou des tables LUT si un écart ΔE00
  ou un profil personnalisé l'exige, sans toucher à la session ni aux commandes ;
- ajouter un profil (par exemple un profil ICC importé en M6) en étendant l'énumération ou en
  introduisant un profil dynamique dans l'arbre de rendu ;
- supprimer `lcms2` du chemin de validation si une machine de CI sans bibliothèque C l'exige,
  les tests restant alors sur un corpus de référence figé.

Conditions de révision : échec durable du seuil ΔE00, besoin d'affichage grand gamut P3 sans
écrêtage (M9), import de profils ICC arbitraires (M6), passage à un pipeline 16 bits/flottant
ou GPU (M9). Le retour en arrière consiste à restreindre `ColorProfile` à `Srgb` et à conserver
la métadonnée `color_space` comme simple libellé, sans migration de données.

## Références

- `docs/PLAN.md` §5 (M5), §6 (budget), §7.1 (seuils ΔE00)
- `docs/ARCHITECTURE.md` §1 (règles de dépendance), §3.1, §4 (port `ColorEngine`), §7
- `docs/FEATURES.md` `CLR-01`, `CLR-02`, `CLR-03`, `CLR-04`, `DOC-01`
- `ui/lib/domain/catalog.dart` (`colorProfiles`)
- `docs/analysis/specs/M5/` (fiches `CLR-01` à `CLR-03`, `DOC-01`)
- ADR-0003 (modèle couleur), ADR-0007 (tuiles et COW), ADR-0017 (historique),
  ADR-0018 (modèle de rendu dérivé), ADR-0021 (vue affine), ADR-0023 (réglages),
  ADR-0024 (aperçu temps réel)
- `docs/clean-room/JOURNAL-M5.md`
