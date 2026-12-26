# ADR-0037 — Convertisseur d'import PSD → `.pixelity` et politique de conversion destructive

- **Statut** : accepté — **Phase 3 avancée (2026-12-26)** : parseur PSD v1 8/16 bits RVB, niveaux de gris, indexé et CMJN (conversions destructives tracées), mapping raster/groupe/masque, remplissages couleur `SoCo` et réglages `nvrt`/`levl`/`blnc`/`hue2`/`curv`/`vibA`/`blwh`/`mixr`/`expA`/`post`/`thrs`, fallback image fusionnée, rapport d'import structuré, politiques Stricte/Compatibilité/Automatique + confirmation/rapport UI, mutations/fuzzing déterministe et benchmark hôte 12 MP (P3.1–P3.5 partiels) ; bake natif texte/vecteur/réglages/effets, PSB/32 bits/Lab et corpus Photoshop/GIMP restent à faire
- **Date** : 2026-12-25
- **Décideurs** : architecture cœur, entrées/sorties, UI, sécurité
- **Jalon** : Phase 1.5 (prérequis) puis Phase 3 (import PSD/PSB et conversions)

## Contexte

L'objectif produit de la Phase 3 est de pouvoir ouvrir un fichier PSD/PSB
Adobe dans Pixelity en le convertissant en document `.pixelity` natif, avec
un rapport transparent des conversions et sans jamais modifier ni corrompre
le fichier source (`psd_compatibility.md` §5). Le format PSD est riche,
partiellement documenté et ne correspond pas au modèle Pixelity :
16/32 bits, CMYK/Lab, smart objects, filtres dynamiques, blend-if, styles
étendus, texte riche et certains réglages n'ont pas d'équivalent natif.

La Phase 1.5 devait fournir au convertisseur les briques qui évitent de
tout aplatir : ICC brut (PP.1), réglages compatibles PSD (PP.2), sémantique
de calque PSD (PP.3), calques de remplissage et masques vectoriels (PP.4), puis
styles étendus, texte riche et vecteurs enrichis (PP.5). La Phase 1.5 est
désormais **close** (P0-1..P0-4, PP.1–PP.6 terminés) et le jalon « Go
convertisseur » est **validé**. Le 2026-12-26, le socle d'import a démarré :
`pixelity-io::psd` lit les PSD v1 RGB 8 bits (Raw/RLE/ZIP/prédiction),
ressources ICC/DPI, calques raster, groupes `lsct`, noms `luni` et masques
`-2`, avec limites/erreurs typées ; `psd_to_pixelity` produit une archive
`.pixelity` (raster, groupes, masques, opacité/modes/visibilité/écrêtage) et
détecte `8BPS`/`.psd` à l'ouverture. P3.2 est livré (rapport `PsdImportReport`, `inspect_psd`/`import_psd`, DTO
FFI, politiques Stricte/Compatibilité/Automatique, dialogue de confirmation et
rapport dans l'accueil) ; P3.4 est partiellement livré (16 bits → 8 bits,
niveaux de gris/indexé/CMJN → RVB8 avec avertissements, fallback image
fusionnée si calques sans pixels exploitables) ; le bake natif des
réglages/effets/texte/vecteur, les profils ICC CMJN et P3.5
(corpus/fuzzing/benchmarks), ainsi que PSB/32 bits/Lab/Multichannel/Duotone et
descripteurs, restent à réaliser.

Contraintes :

- **jamais de panique** sur un fichier hostile, corrompu ou tronqué : erreur
  typée stable, aucun état de session muté en cas d'échec ;
- **fichier source jamais modifié** : toute conversion s'applique au document
  `.pixelity` produit ; le PSD source reste intact ;
- **aucune perte silencieuse** : chaque conversion destructive ou
  approximation est listée dans un rapport d'import et, par défaut, les
  conversions destructives ne s'appliquent qu'après autorisation explicite ;
- **`.pixelity` reste le maître sans perte** (ADR-0036) : l'import produit un
  document natif `.pixelity`, pas un PSD modifié ;
- **pas de dépendance Git ni GPL** : `core/deny.toml` interdit les sources
  Git ; GIMP/Krita restent des références comportementales, pas des sources
  de code ; `pixelity-io` reste sans `unsafe` ;
- **gate** : aucun lot P3.x (ni P2.x) ne démarre avant la revue de sortie
  « Go convertisseur » de la Phase 1.5.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Import natif strict : refuser tout PSD non représentable sans perte | zéro conversion destructive | très peu de PSD réels ouvrables ; contredit l'objectif « lire n'importe quel PSD Adobe » avec résultat utile | moyen |
| B — Conversion avec hiérarchie native → approximée → proxy → composite, autorisation explicite des conversions destructives et rapport transparent | lisibilité large des PSD réels, pertes tracées et consenties, fichier source intact, `.pixelity` maître | moteur de conversion et rapport plus riches, tests d'oracle et UI d'autorisation à construire | moyen (maîtrisé par les garde-fous) |
| C — Aplatir d'office tout PSD en image fusionnée | trivial, rendu fidèle au composite | perte totale des calques, édition impossible, aucune valeur ajoutée par rapport à une ouverture PNG | élevé (produit) |
| D — Convertir silencieusement en destructif sans dialogue | simplicité UI | viole le consentement utilisateur, risque de perte de travail non comprise | inacceptable |

## Décision

**Option B** : le convertisseur d'import PSD/PSB → `.pixelity` applique une
hiérarchie de fidélité explicite, un rapport d'import transparent et une
politique d'autorisation des conversions destructives. **Le convertisseur
n'est pas encore implémenté** ; cet ADR fixe le contrat à réaliser en Phase 3
(lots P3.1–P3.5), après le jalon « Go convertisseur ».

### 1. Niveaux de fidélité

Pour chaque élément PSD, le convertisseur choisit dans l'ordre :

1. **Natif** : représentation directe dans le modèle Pixelity (calque
   raster, groupe, masque bitmap, modes de fusion, opacité, visibilité,
   sémantique de calque PP.3, calques de remplissage/masques vectoriels PP.4,
   styles de calque étendus, surcharges de texte riche par plages et vecteurs
   multi-remplissages/contours PP.5 pour le sous-ensemble modélisé, réglages
   PSD structurés PP.2 pour le sous-ensemble validé, profil ICC PP.1) ;
2. **Approximé** : équivalent Pixelity proche, avec avertissement
   (ex. `Dissolve` → Normal + opacité approchée, paramètres non modélisés
   ramenés à une valeur proche) ;
3. **Proxy** : conversion en calque raster/proxy visible (bake du rendu
   d'un réglage, d'un effet, d'un style, d'un texte, d'un vecteur ou d'un
   smart object, avec nom explicite et entrée de rapport) ;
4. **Aplatissement** : fusion du groupe/calque affecté lorsque le proxy
   isolé est impossible ;
5. **Fallback composite** : en dernier recours, utiliser l'image fusionnée
   embarquée du PSD, avec avertissement explicite « calques perdus, image
   fusionnée utilisée » ; si aucune image fusionnée n'est disponible et que
   la reconstruction est impossible, erreur typée
   (`psd_missing_composite`/`unsupported_psd_feature`).

Les éléments inconnus ou hors périmètre (guides, grilles, layer comps,
plugins, 3D, vidéo, canaux spot, chemins nommés, sélection active,
historique) sont ignorés avec avertissement ou conservés comme blocs bruts
optionnels (voir §5) ; aucun n'est supprimé silencieusement.

### 2. Rapport d'import transparent

L'import expose un rapport structuré minimal (type `PsdImportReportDto` ou
équivalent `pixelity-app`/FFI) contenant :

- nom de fichier, version PSD/PSB, dimensions, profondeur, mode couleur ;
- nombre de calques lus, nombre de groupes, statut de l'image fusionnée ;
- une liste d'entrées `{ feature, layer_name, action, message, severity }`
  où `action` vaut `native`, `approximated`, `converted_destructive`,
  `ignored` ou `unsupported` ;
- le résumé des conversions proposées/effectuées et la politique ou
  l'autorisation utilisateur appliquée ;
- un avertissement si l'ouverture s'est rabattue sur l'image fusionnée
  (perte de calques) ou si des polices ont été substituées/absentes ;
- le rappel que le document produit est un `.pixelity` natif et que le PSD
  source est resté intact.

Le rapport est visible après import (dialogue/panneau ou liste
d'avertissements) et reste consultable dans la session ; il n'est jamais
seulement journalisé.

### 3. Autorisation utilisateur et politique de conversion destructive

Trois politiques sélectionnables dans l'UI/les réglages, jamais silencieuses :

| Politique | Comportement | Usage |
|---|---|---|
| **Stricte** | ouvre uniquement ce qui est représentable sans conversion destructive ; liste les blocages | zéro perte d'édition |
| **Compatibilité visuelle** (défaut recommandé) | convertit les opérations non destructives sans équivalent en calques raster/proxies **après confirmation explicite** (dialogue listant les conversions) | cas général : lire un PSD et continuer à travailler |
| **Automatique / toujours autoriser** | applique les mêmes conversions sans dialogue (préférence avancée), rapport toujours visible | lots/automatisation par utilisateurs avertis |

Règles impératives :

- **aucune conversion destructive n'a lieu sans autorisation** de la
  politique/dialogue choisi ;
- **le fichier PSD source n'est jamais modifié** ; « Enregistrer » après
  import écrit un `.pixelity`, jamais le PSD source ; l'export PSD est une
  action explicite distincte (ADR-0036) ;
- **traçabilité** : chaque conversion crée un nom de calque explicite
  (ex. `[Converti] Ombre portée`, `[Rasterisé] Texte …`) et une entrée de
  rapport ; une entrée d'historique « Ouverture PSD — conversions
  appliquées » est ajoutée ;
- **atomicité de session** : une erreur d'import/validation ne remplace pas
  le document courant (même principe que `openDocumentBytes` aujourd'hui) ;
- **réversibilité autant que possible** : les blocs/données d'origine non
  représentables peuvent être conservés dans le `.pixelity` (métadonnées/
  blocs bruts optionnels) tant qu'aucune modification ne les invalide ; toute
  modification du calque converti invalide cette conservation et un
  ré-export PSD ne réinjecte pas silencieusement des données devenues fausses.

### 4. Fichier hostile : jamais de panic, limites et budgets

Le parseur PSD/PSB (Phase 3) suit les règles de robustesse de `pixelity-io` :

- **validation avant allocation** : dimensions, rectangles, longueurs,
  multiplications `width × height × channels × bytes` vérifiées avec
  dépassement contrôlé ;
- **limites par défaut**, alignées sur Pixelity :
  - dimensions plafonnées par la politique Pixelity (32 768 px par côté et
    100 Mpx par défaut, garde-fous paramétrables ; PSD v1 jusqu'à 30 000 px,
    PSB v2 avec longueurs 64 bits lu sous les mêmes plafonds) ;
  - nombre maximum de calques (ex. 4 096), profondeur de groupes (ex. 64) ;
  - taille maximale de fichier/ressources/blocs décompressés : 512 Mio
    (aligné sur `MAX_ARCHIVE_UNCOMPRESSED_BYTES`), budgets par calque/masque ;
- **décodage paresseux** des canaux : ne décoder les pixels que pour les
  calques retenus, libérer progressivement, limiter les budgets cumulés ;
- **refus typé** (`invalid_psd`, `unsupported_psd_feature`, `psd_too_large`,
  `psd_corrupt`, `psd_conversion_required`, `psd_missing_composite`… alignés
  sur `IoError`/`PixelityError`) des longueurs/rectangles hors bornes,
  canaux dupliqués, groupes malformés, cycles de smart objects, chemins à
  profondeur excessive, blocs tronqués ou incohérents ;
- **aucun `unsafe`** dans `pixelity-io` ; aucune dépendance Git (`deny.toml`
  `allow-git = []`) ; licences permissives uniquement ; GIMP/Krita
  uniquement comme oracles comportementaux.

### 5. Blocs inconnus et conservation optionnelle

- En import, les blocs inconnus peuvent être conservés dans le `.pixelity`
  sous forme de blocs bruts/métadonnées optionnels pour permettre un
  ré-export PSD non modifié. Cette conservation est une option de fidélité
  du convertisseur, **pas une exigence du format natif `.pixelity`**.
- En cas de conversion destructive, ces blocs peuvent devenir incohérents :
  ils ne sont pas réinjectés automatiquement dans un PSD modifié et le
  rapport le signale.
- Les blocs de ressources utiles (ICC 1039, résolution 1005, etc.) sont
  mappés vers les champs natifs quand ils existent (ICC brut PP.1, DPI,
  dimensions) ; les autres sont ignorés avec avertissement.

### 6. Fallback composite PSD comme oracle

- L'image fusionnée embarquée du PSD (« Maximize Compatibility ») sert de
  **fallback d'import** lorsque les calques ne peuvent pas être représentés
  de façon fiable, avec avertissement explicite.
- Elle sert aussi d'**oracle de comparaison** : le rendu Pixelity du document
  converti/importé est comparé au composite PSD (ΔE00/SSIM/PSNR via
  `pixelity-core::metrics`), avec seuils documentés par type de contenu ; le
  corpus de tests inclut des PSD Photoshop réels (oracles), des fixtures
  `psd-tools`/`ag-psd` épinglées et des PSD synthétiques/corrompus.
- PSD sans image fusionnée : reconstruire depuis les calques si possible,
  sinon erreur typée/import partiel averti.

### 7. Sécurité, fuzzing et périmètre de validation

- Fuzzing `cargo-fuzz` du parseur PSD (hors build Android) ou, à défaut,
  tests de mutation ; corpus de fichiers tronqués/corrompus/hostiles ;
- tests d'atomicité de la session et de non-modification du fichier source ;
- tests de politique : aucune conversion destructive sans confirmation en
  mode « Compatibilité visuelle », comportement « Stricte » et
  « Automatique » distinct, rapport toujours cohérent ;
- tests FFI/Dart/UI du dialogue d'autorisation, de l'annulation et de
  l'affichage des avertissements ;
- validation croisée des PSD importés/réexportés dans PhotoCraft, GIMP,
  Krita et `psd-tools`, avec écarts connus documentés (texte, modes de
  fusion, effets).

### 8. Statut d'implémentation

- **Démarré (P3.1/P3.3 partiels)** : parseur robuste `read_psd` pour PSD v1
  RGB 8 bits (Raw/RLE/ZIP/ZIP+prédiction, ressources ICC 1039/DPI 1005,
  calques, groupes `lsct`, noms `luni`, masques `-2`), limites mémoire/tailles
  et erreurs typées (`invalid_psd`, `psd_corrupt`, `psd_too_large`,
  `psd_missing_composite`, `unsupported_psd_feature`) ; `psd_to_pixelity`
  mappe calques raster, groupes, masques et propriétés de calque, avec repli
  sur l'image fusionnée si aucun calque ; détection `8BPS`/`.psd` à
  l'ouverture. Validé par tests Rust/FFI/UI et un PSD de référence `psd-tools`.
- **Livré (P3.2)** : rapport d'import structuré (`PsdImportReport`,
  `PsdImportIssue`), inspection sans mutation (`inspect_psd`), politiques
  Stricte/Compatibilité visuelle/Automatique, détection des blocs PSD courants
  (texte `TySh`, vecteurs/masques `vmsk`/`vsms`, remplissages `SoCo`/`GdFl`/
  `PtFl`, effets `lfx2`/`lrFX`, réglages PSD, smart objects, `Dissolve`),
  DTO FFI (`PsdImportReportDto`, `inspect_psd_document`,
  `open_document_bytes_with_import_policy`, `import_psd_document`,
  `last_import_report`), modèles Dart et UI (dialogue de confirmation des
  conversions destructives + rapport après import).
- **Partiel (P3.4)** : conversions destructives couleur/profondeur livrées —
  PSD 8/16 bits RVB, niveaux de gris, indexé (palette) et CMJN (formule
  approximative) convertis en tuiles RVB8 avec entrées de rapport ; fallback
  sur l'image fusionnée quand les calques ne contiennent aucun pixel
  exploitable ; les remplissages couleur `SoCo` et les dégradés `GdFl`
  linéaire/radial (arrêts couleur/opacité fusionnés, lissage Classique
  échantillonné en arrêts linéaires, angle/échelle/inversion/décalage) sont
  mappés en `LayerKind::Fill` natif, les autres géométries/modes de dégradé
  restant signalés ; les réglages natifs `nvrt`, `levl`, `blnc`, `hue2`,
  `curv`, `vibA`, `blwh`, `mixr`, `expA` produisent des calques `Adjustment`
  avec contrôles `psd.*`/natifs ; le bake natif des réglages/effets/texte/
  vecteur (descripteurs `ActionDescriptor`/`EngineData`) et les profils ICC
  CMJN restent à faire.
- **Partiel (P3.5)** : fixture de référence `psd-tools` (groupe + masques),
  mutations/fuzzing déterministe sans panique et avec erreurs typées, benchmark
  hôte PSD 12 MP (`docs/benchmarks/PSD.md` : `write_psd` 67,79 ms,
  `read_psd` 83,89 ms, 26,59 Mo) ; corpus Photoshop/GIMP/Krita, oracle
  composite ΔE00/SSIM et `cargo-fuzz` continu restent à faire.
- **Non livré** : PSB, 32 bits, Lab/Multichannel/Duotone et descripteurs
  `ActionDescriptor`/`EngineData` renvoient une erreur typée.
- **Prérequis Phase 1.5** : clos (P0-1..P0-4, PP.1–PP.6 terminés, jalon « Go
  convertisseur » validé). Le modèle de destination fournit l'ICC brut, les
  réglages PSD, la sémantique de calques, les remplissages/masques vectoriels
  et PP.5, qui restent à exploiter par les lots P3.2–P3.4.
- L'ADR-0036 couvre l'export `.pixelity` → `.psd` (socle P2.1–P2.3 partiel
  livré) ; cet ADR ne prétend ni que l'import complet ni que les proxies sont
  disponibles.

## Conséquences

- **Positives** :
  - un contrat clair et testable pour l'import PSD, sans perte silencieuse ;
  - les conversions destructives sont consenties, tracées et réversibles
    autant que possible dans le `.pixelity` natif ;
  - la hiérarchie native → approximée → proxy → composite maximise la
    fidélité tout en garantissant un résultat utile pour les PSD non
    représentables ;
  - la sécurité est intégrée dès la conception (limites, typage d'erreurs,
    fuzzing, aucun `unsafe`), protégeant l'application et les fichiers ;
  - le PSD source n'est jamais modifié et le `.pixelity` reste maître.
- **Négatives / limites assumées** :
  - les PSD 16/32 bits, CMYK/Lab, smart objects, filtres, blend-if, motifs/
    patterns, styles de groupe, texte riche hors du sous-ensemble modélisé
    (pas de sélection canvas complète) restent des conversions destructives ou
    des fallbacks avec perte d'édition, signalés à l'utilisateur ;
  - la fidélité visuelle exacte avec Photoshop n'est pas garantie (polices,
    modes de fusion, moteurs d'effets) : seuils et tolérances à documenter ;
  - un moteur de conversion/rapport/politique complet (parseur, descripteurs
    `ActionDescriptor`, `EngineData`, prédiction ZIP, proxy/bake, UI) est un
    chantier important ;
  - la conservation des blocs inconnus est optionnelle et non requise par le
    format `.pixelity` ;
  - le convertisseur n'est pas livré à ce stade : le gate « Go convertisseur »
    est validé (Phase 1.5 close) mais les lots P3.x restent à réaliser ; aucun
    code PSD n'a été écrit.
- **Impacts futurs** : `core/pixelity-io/src/psd/**` (parseur, mapping,
  rapport), `core/pixelity-render-cpu` (bake/proxies), `core/pixelity-app`
  (politique/rapport/commande), `core/pixelity-ffi` (DTO options/rapport,
  API), `ui/lib/**` (dialogue/liste d'avertissements, politique),
  documentation et corpus de tests.

## Réversibilité

Coût **moyen**. Le convertisseur est isolé derrière
`psd_to_pixelity(octets, options) → SessionArchive + rapport`, sans modifier
le format natif `.pixelity` ni le modèle au-delà des champs additifs de la
Phase 1.5. On peut :

- faire évoluer la politique par défaut (Stricte/Compatibilité/Automatique)
  et les seuils de fidélité sans changer le format natif ;
- remplacer/étendre le parseur ou le moteur de conversion derrière la même
  API et les mêmes types de rapport ;
- ajouter ou retirer des mappings natifs (réglages, styles, texte) au fur et
  à mesure des tests d'oracle, en gardant les fallbacks proxy/composite ;
- différer des fonctionnalités (PSB, blocs inconnus, conservation des
  données d'origine) sans casser les PSD déjà convertis.

Conditions de révision : démarrage des lots P3.x après le jalon « Go
convertisseur » (validé), résultats des tests d'oracle composite, contraintes
mémoire Android, ou demande produit de fidélité supérieure (P1 styles/texte/
vecteurs enrichis, désormais modélisés en PP.5). Le retour en arrière consiste
à durcir la politique par défaut ou à limiter les mappings natifs, le
`.pixelity` et le PSD source restant intacts.

## Références

- `psd_compatibility.md` — §3.6 (Phase 1.5), §5 (Phase 3, matrice de
  fidélité, politique, critères d'acceptation), §6, §7, §8
- `docs/adr/0036-format-natif-pixelity-et-convertisseur-psd.md`
- `docs/adr/0022-couleur-lineaire-profils-icc.md`,
  `docs/adr/0025-codecs-images-metadonnees-heic.md`,
  `docs/adr/0031-styles-calque-non-destructifs.md`,
  `docs/adr/0033-retouche-classique-m8-et-effets.md`
- `core/deny.toml`, `core/pixelity-io/src/lib.rs`,
  `core/pixelity-core/src/metrics.rs`
- `docs/ARCHITECTURE.md`, `docs/FEATURES.md`, `docs/PARITY.md`
