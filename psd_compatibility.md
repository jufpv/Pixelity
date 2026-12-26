# Pixelity — Compatibilité PSD : analyse complète et plan d'action

- **Date** : 2026-12-21
- **Base analysée** : `main` @ `99d17ed` (Pixelity, cœur Rust + UI Flutter, Android/macOS)
- **Objet** : faire de `.pixelity` l'extension du système natif de sauvegarde des documents Pixelity, et traiter le support Adobe techniquement comme un **convertisseur PSD ↔ `.pixelity`**, en avançant par étapes mesurables :
  1. analyse du format PSD et de l'écosystème open source (dont PhotoCraft) ;
  2. **phase préalable au convertisseur** : consolider le modèle documentaire et le rendu Pixelity (couleur/ICC, réglages compatibles PSD, sémantique de calques, calques de remplissage/masques vectoriels) pour qu'un PSD puisse être représenté correctement sans tout aplatir ;
  3. format natif `.pixelity` + convertisseur d'export `.pixelity` → `.psd` conforme à la structure Adobe, limité aux capacités de Pixelity ;
  4. convertisseur d'import `.psd` → `.pixelity` lisant tout PSD Adobe, avec autorisation explicite de conversions non destructives → destructives pour compatibilité.
- **Statut** : proposition d'architecture et plan d'action — première étape implémentée : extension native `.pixelity`, WAL/récents/UI/Android migrés et convertisseur factice `.imgn` → `.pixelity`. **Phase 1.5 et PP.5 terminées (2026-12-25)** : PP.1 à PP.4 (P0) et PP.5 (P1 : styles étendus, texte riche UI, vecteurs enrichis) implémentés et testés, PP.6/revue de sortie réalisés, **jalon « Go convertisseur » validé**. **Convertisseur PSD en cours (2026-12-26)** : export PSD RGB/RGBA 8 bits RLE avec calques raster, masques, groupes `lsct`, noms `luni`, ICC/DPI, composite (4 canaux si transparence), **proxies raster** pour texte/vecteur/remplissage et calques raster portant styles/effets/transformation/masque paramétré + **rapport d'avertissements d'export** (FFI/Dart/UI) ; import PSD v1 **8/16 bits RVB, niveaux de gris, indexé et CMJN** (parseur Raw/RLE/ZIP/prédiction, ressources, calques, groupes, masques, limites/erreurs typées, conversions couleur/profondeur documentées), mapping raster/groupe/masque, **fallback image fusionnée si les calques n'ont aucun pixel exploitable ou si un calque texte/vecteur/réglage/effets visible est sans pixels**, **calques de remplissage couleur unie `SoCo` et dégradés `GdFl` linéaire/radial (arrêts couleur/opacité fusionnés, lissage Classique échantillonné, angle/échelle/inversion/décalage) mappés nativement en `LayerKind::Fill`**, **réglages `nvrt` (Inversion), `levl` (Niveaux via `psd.levels.*`), `blnc` (Balance couleur via `psd.colorBalance.*`), `hue2` (Teinte/Saturation via `psd.hsl.*`), `curv` (Courbes via `psd.curves.*`), `vibA` (Vibrance), `blwh` (Noir & blanc via `psd.bw.*`), `mixr` (Mélangeur de canaux via `psd.mixer.*`), `expA` (Exposition), `post` (Postérisation) et `thrs` (Seuil) mappés nativement en calques `Adjustment` + instances appliquées**, **rapport d'import structuré + politiques Stricte/Compatibilité visuelle/Automatique + confirmation et rapport UI** (P3.2). **P3.5 partiel** : fixture de référence psd-tools, mutations/fuzzing déterministe sans panique (erreurs typées), benchmark hôte PSD 12 MP (`write_psd` 67,79 ms / `read_psd` 83,89 ms / 26,59 Mo, `docs/benchmarks/PSD.md`). **Restent non livrés** : styles/effets de groupe à l'export, modes avancés de réglages partiels (`useTint` B&W, coloration HSL, gamma Exposition ≠ 1, constante du mélangeur), modes avancés de dégradés `GdFl` (angulaire/réfléchi/losange, Perceptif/Linéaire/Lissage, arrêts avant/arrière-plan, bruit, points médians ≠ 50) et motifs `PtFl`, bake texte/vecteur/effets (`ActionDescriptor`/EngineData), PSB/32 bits/Lab/Multichannel/Duotone, profils ICC CMJN, corpus Photoshop/GIMP/Krita et oracle composite ΔE00/SSIM.

---

## 1. Résumé exécutif

### 1.1 Décision recommandée

1. **Renommer le système natif en `.pixelity`** : `.pixelity` devient l'extension de sauvegarde par défaut et le **format maître sans perte** de Pixelity (évolution directe du conteneur `.imgn` : ZIP64 versionné, manifeste JSON, tuiles brutes `.imgnr`, écriture atomique). `.imgn` reste lisible en rétrocompatibilité (et les anciens fichiers peuvent être réenregistrés en `.pixelity`).
2. **Traiter le support Adobe comme un convertisseur autour de `.pixelity`** :
   - **Export** `.pixelity` → `.psd` : produit un PSD standard ouvrable dans Photoshop, PhotoCraft, GIMP, Krita, Photopea, avec la structure Adobe complète (en-tête, ressources, enregistrements de calques, image fusionnée de compatibilité), les calques raster/groupes/masques/opacité/modes de fusion/visibilité/ordre nativement, et des **proxies raster** pour ce que PSD ne représente pas directement (texte/vecteur riches, réglages, effets, styles, transformations aplaties, recadrage…). Le `.pixelity` reste la source de vérité ; l'export PSD est une **copie de compatibilité** potentiellement avec perte pour les fonctionnalités non représentables, signalée à l'utilisateur.
   - **Import** `.psd` → `.pixelity` : lit un PSD/PSB Adobe, construit un document `.pixelity` (calques natifs + proxies + conversions autorisées) et affiche un rapport de compatibilité. Le PSD source n'est jamais modifié.
3. **Ne plus dépendre d'un bloc d'extension privé dans le PSD pour garantir le round-trip Pixelity** : le maître sans perte étant `.pixelity`, le PSD n'a pas à porter l'état natif complet. Un éventuel bloc privé optionnel pourra être étudié plus tard pour un aller-retour PSD non modifié, mais il n'est ni requis ni recommandé par défaut.
4. **Ne pas dépendre directement de PhotoCraft en tant que dépendance Git** : son crate `craft-psd` est dans `storytold/craft-libs` (dépendance Git épinglée), alors que `core/deny.toml` refuse toute source Git (`allow-git = []`), et que PhotoCraft cible Rust 1.95 / edition 2024 quand Pixelity cible Rust 1.85 / edition 2021.
5. **S'inspirer de PhotoCraft, psd-tools, ag-psd et du comportement de GIMP/Krita** pour la spécification, les formats de blocs, la stratégie « blocs inconnus conservés » et les corpus de test. Implémenter un module dédié de conversion dans `pixelity-io` (ou un crate `pixelity-psd` sans dépendance au domaine), après un spike comparant :
   - implémentation propre à partir de la spécification Adobe publique ;
   - réutilisation ciblée de `craft-psd` (MIT/Apache-2.0) **vendorisée** avec notices de licence, si son périmètre et ses dépendances conviennent.

### 1.2 Les phases en une phrase

| Phase | Objectif | Critère de sortie |
|---|---|---|
| **Phase 1 — Analyse** | Comprendre PSD, les implémentations open source et le modèle Pixelity ; figer les décisions (`.pixelity` natif, convertisseur PSD) | ADR + matrice de capacités + corpus de test + spike parser/écriture ; aucun changement visible utilisateur |
| **Phase 1.5 — Phase préalable au convertisseur** | Consolider Pixelity avant le convertisseur : ICC/couleur, réglages compatibles PSD, sémantique de calques PSD, calques de remplissage et masques vectoriels (P0) ; optionnellement styles étendus, texte riche, vecteurs enrichis (P1) | Les P0 sont implémentés, testés (goldens + parité CPU/GPU) et archivés dans `.pixelity` ; le convertisseur n'a plus à aplatir les cas PSD courants |
| **Phase 2 — `.pixelity` natif + convertisseur d'export PSD** | Renommer le format natif en `.pixelity` et écrire le convertisseur `.pixelity` → `.psd` avec la structure Adobe limitée au sous-ensemble que Pixelity sait projeter | Un document `.pixelity` enregistré par défaut se réouvre sans perte ; son export `.psd` s'ouvre dans Adobe/PhotoCraft/GIMP/Krita avec l'image fusionnée correcte et des avertissements explicites sur les limites |
| **Phase 3 — Convertisseur d'import PSD → `.pixelity` et conversions** | Lire n'importe quel PSD/PSB Adobe et le convertir en document `.pixelity`, avec rapport de compatibilité et autorisation de conversions destructives | Un corpus de PSD réels se convertit en `.pixelity` avec image fidèle (natif, proxy raster, ou image fusionnée) et un rapport explicite liste les conversions ; jamais de corruption silencieuse |

---

## 2. Analyse complète de Pixelity

### 2.1 Flux actuels d'enregistrement et d'ouverture

| Étape | Aujourd'hui | Fichiers clés |
|---|---|---|
| Modèle documentaire | `SessionArchive` pur : document, calques, contenu raster COW, masques, réglages, contrôles, source, recadrage, sélection, avant-plan, `preview_bypass` | `core/pixelity-app/src/archive.rs` |
| Format natif | Aujourd'hui `.imgn` 1.0 : ZIP déterministe + `manifest.json` + tuiles `.imgnr` 256² RGBA8 non prémultipliées, DEFLATE, écriture atomique ; **cible : `.pixelity`** (nouvelle extension du même système natif) | `core/pixelity-io/src/imgn.rs`, `docs/adr/0026-format-imgn-zip-versionne.md` |
| Sauvegarde | Aujourd'hui `SessionHandle::save_native_document()` → `write_archive(&archive)` ; UI « Enregistrer (.imgn) » ; nom `${document.name}.imgn` → **cible : `.pixelity` par défaut** ; `.psd` uniquement via le convertisseur d'export | `core/pixelity-ffi/src/api/engine.rs`, `ui/lib/features/editor/editor_screen.dart` |
| Ouverture | `open_document_bytes()` : ZIP/`.imgn` → `read_archive` ; `.svg`/contenu SVG → `archive_from_svg` ; sinon `decode_image` (PNG/JPEG/WebP/TIFF/HEIC). **Cible : accepter aussi `.pixelity` et convertir `.psd`/`.psb` via le convertisseur vers `.pixelity`** | `core/pixelity-ffi/src/api/engine.rs`, `core/pixelity-ffi/src/api/import.rs`, `core/pixelity-io/src/codec.rs` |
| Export plat | `export_document_bytes()` : rendu 1:1, échelle plus proche voisin, conversion de profil, `encode_image` PNG/JPEG/WebP sans perte/TIFF ; SVG traité à part ; PSD/PDF/HEIC refusés `unsupported_format` | `core/pixelity-ffi/src/api/engine.rs`, `core/pixelity-io/src/codec.rs`, `core/pixelity-io/src/svg_export.rs` |
| Feuille d'export | PSD présent dans le catalogue avec `experimental: true` et refusé avant appel ; estimation indicative `p * 0,7` | `ui/lib/domain/catalog.dart`, `ui/lib/features/editor/export_sheet.dart` |
| Autosave / reprise | WAL `autosave.imgn.wal` : trames CRC32 dont la charge utile est une archive `.imgn` complète → à renommer/faire évoluer en instantanés `.pixelity` (avec lecture de l'ancien nom) | `core/pixelity-io/src/wal.rs`, `core/pixelity-app/src/actor.rs` |
| Récents | 20 archives `.imgn` réelles + `index.json` dans `<stockage>/recents/` → archives internes `.pixelity` | `core/pixelity-io/src/recents.rs` |
| Android | Canal `fr.dynatech.pixelity/io` : `pickDocument` (`EXTRA_MIME_TYPES` avec `image/*`, SVG, octet-stream, ZIP, `.imgn`), `saveDocument` (`ACTION_CREATE_DOCUMENT`), `shareDocument` → ajouter `.pixelity` et les MIME PSD | `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/MainActivity.kt` |
| Pont FFI | Contrat **0.7.0** ; DTO plats ; `saveNativeDocument()` / `openDocumentBytes()` / `exportDocumentBytes()` → `.pixelity` natif + convertisseur PSD explicite | `core/pixelity-ffi/src/api/{mod.rs,engine.rs,dto.rs}` |
| UI | Menu Plus : « Enregistrer (.imgn) », « Exporter le document », « Partager (PNG) » ; propriétés : « `.imgn` (conteneur ZIP versionné) » → **« Enregistrer (.pixelity) » par défaut, « Exporter en PSD (compatibilité Adobe) »** ; libellés FR/EN | `ui/lib/features/editor/editor_screen.dart`, `ui/lib/core/l10n.dart` |
| Documentation | README/ARCHITECTURE/M6/FEATURES/PARITY annoncent PSD/SVG/PDF en V2 ou refusés, alors que **SVG est déjà importé/exporté** dans le code : dérive documentaire à corriger au passage | `README.md`, `docs/ARCHITECTURE.md`, `docs/M6.md`, `docs/FEATURES.md`, `docs/PARITY.md` |

### 2.2 Ce que Pixelity sait représenter (périmètre candidat PSD)

| Domaine | Modèle / capacités | Implications PSD |
|---|---|---|
| Document | nom, largeur/hauteur, résolution DPI, `color_space` (sRGB, Display P3, Adobe RGB, ProPhoto RGB, Niveaux de gris), `bit_depth` **déclaré** (8 en pratique), `dirty`, `seed` | PSD 8 bits RGB ; ICC 1039 + résolution 1005 ; les 16/32 bits et CMYK/Lab ne sont pas stockés |
| Tuiles | grille creuse 256², RGBA8 sRGB/droit/non prémultiplié ; grille possiblement bornée ou non bornée avec `content_bounds` | PSD stocke des rectangles de calque `top,left,bottom,right` : projeter les tuiles vers un rectangle de calque |
| Calques | `Raster`, `Group`, `Text`, `Vector`, `Adjustment` ; ordre **haut → bas** dans l'archive, composition inversée | PSD ordonne les enregistrements **bas → haut** ; inversion obligatoire et conversion profondeur ↔ groupes `lsct` |
| Propriétés | opacité `f32 [0,1]`, mode de fusion parmi 27 (dont `Traversant` réservé aux groupes), visible, verrouillé, `depth`, transformation affine libre `a,b,c,d,e,f`, boîte englobante | PSD : opacité 0..255, mode clé 4 caractères, flags visibilité, pas de transformation affine libre sur calque raster (sauf smart object) ; **aucun clipping mask ni opacité de remplissage distincte dans Pixelity** |
| Masques | masque bitmap 8 bits par calque (`content.masks`, `has_mask`), pas de masque vectoriel ni densité/plume | canaux PSD `-2` / `-3` ; densité/plume PSD non modélisées |
| Raster | composition de calques, 27 modes W3C/PDF, groupes isolés/traversants, recadrage non destructif `CropSpec`, transformation de calque échantillonnée bilinéaire | recadrage et transformation doivent être aplatis dans le PSD exporté ; ils restent non destructifs dans le `.pixelity` maître |
| Réglages M5 | 18 ajustements non destructifs (`exposure`, `whiteBalance`, `levels`, `curves`, `clarity`, `hsl`, `vibrance`, `colorBalance`, `channelMixer`, `monochrome`, `colorReplace`, `invert`, `lut`, `sharpen`, `denoise`, `deband`, `colorMatch`, `superResolution`) avec `AppliedAdjustment` + `ControlStore` (`adj:<instance>`) | correspondance partielle avec les calques de réglage PSD ; paramètres non équivalents à convertir (proxy) ou à conserver dans le `.pixelity` natif |
| Effets M8 | 31 effets classiques non destructifs par calque (`EFFECT_IDS`), contrôles `effect:<id>`, pile ordonnée | pas d'équivalent direct PSD hors smart filters ; proxy raster à l'export, état non destructif conservé dans `.pixelity` |
| Styles M7 | contour (`StyleStroke`), ombres portées (`DropShadow`), remplissage (`Fill` uni / dégradés) | correspondance partielle avec effets de calque PSD (`frameFX`, `DrSh`, `SoCo`/`GdFl`) |
| Vecteur M7 | 10 formes ou chemins à nœuds cubiques, sous-chemins, remplissage uni/linéaire/radial, contour (couleur, épaisseur, cap, join, pointillés, dégradé), règle even-odd/nonzero | chemins PSD (`vmsk`/`vsms`, ressources 2000–2997) et calques de remplissage ; mapping faisable mais non trivial |
| Texte M7 | contenu, famille, taille, graisse, couleur, alignement, interlettrage, interligne, ligatures, position, largeur max, texte sur tracé | `TySh` + `EngineData` PSD complexe ; rendu variable selon polices ; proxy raster en phase 2 |
| Sélection / recadrage | sélection active (masque de couverture 8 bits), recadrage `CropSpec` (fenêtre + angle) | non standard dans PSD (sélection non persistée) : conservés dans le `.pixelity` natif |
| Limites de robustesse | `#![forbid(unsafe_code)]`, max 100 Mpx, 32 768 px/côté, archive max 512 Mio, pas de dépendance C dans `pixelity-io` | à étendre aux entrées PSD hostiles (voir §7) |

### 2.3 Écarts structurants entre Pixelity et PSD

1. **Pixelity n'a pas de graphe de composition PSD complet** : pas de clipping masks, pas de blend-if, pas d'opacité de remplissage distincte, pas de smart objects, pas de calques de remplissage natifs, pas de masques vectoriels. En import PSD, ces éléments sont donc soit convertis, soit approximés, soit avertis ; en export, ils n'ont pas de représentation native.
2. **Toutes les opérations non destructives Pixelity ne sont pas des opérations PSD** : les 31 effets M8 et les contrôles M5 n'ont pas d'équivalent Adobe. C'est pourquoi `.pixelity` reste le format maître sans perte ; un `.psd` exporté est une **copie de compatibilité avec perte** pour ces éléments (proxies raster) et doit le signaler.
3. **Le stockage est mono-profondeur 8 bits RGBA** : les PSD 16/32 bits, CMYK, Lab, Indexed, Bitmap, Duotone, Multichannel nécessitent une conversion destructive (ou un fallback sur l'image fusionnée) dans le convertisseur PSD → `.pixelity` en Phase 3.
4. **La chaîne de sauvegarde est couplée à `.imgn`** dans le WAL, les récents, les tests FFI et l'UI : le renommage en `.pixelity` et l'ajout du convertisseur PSD demandent de découpler clairement « format natif `.pixelity` », « convertisseur d'échange PSD » et « instantané interne de session ».
5. **L'ouverture charge tout le fichier en mémoire** (`Vec<u8>` Dart → Kotlin/SAF → Rust) : un gros PSD/PSB peut dépasser les budgets mémoire avant même le parsing. Des limites et éventuellement un chemin fichier/streaming seront nécessaires en Phase 3.
6. **`ImageFormat` et `export_sheet` traitent PSD comme un format plat** : or PSD est un format **documentaire** (calques), pas un encodeur d'image composée. Le convertisseur PSD doit suivre un chemin distinct de l'export PNG/JPEG, comme SVG aujourd'hui ; l'export `.psd` est une conversion de document, pas un export plat.

---

## 3. Phase 1 — Analyse du système PSD et de l'écosystème open source

### 3.1 Le format PSD/PSB selon la spécification Adobe

Référence : *Adobe Photoshop File Formats Specification*, novembre 2019 (document public Adobe), complétée par les retours d'expérience des implémentations open source. Tous les entiers sont **gros-boutiens**.

#### Structure en cinq sections

```text
1. File Header Section (26 octets)
   signature "8BPS", version (1 = PSD, 2 = PSB), 6 octets réservés,
   canaux (1..56), hauteur, largeur, profondeur (1/8/16/32),
   mode couleur (Bitmap=0, Grayscale=1, Indexed=2, RGB=3, CMYK=4,
   Multichannel=7, Duotone=8, Lab=9)
2. Color Mode Data Section (table de couleurs Indexed / données Duotone)
3. Image Resources Section (blocs 8BIM : id, nom Pascal, données)
   - 1005 ResolutionInfo (DPI)
   - 1024 Layer state (index du calque actif, 0 = bas)
   - 1032 Grid & guides
   - 1036 Thumbnail (JPEG RGB) [1033 ancien format BGR]
   - 1039 ICC Profile (octets bruts)
   - 1044 Document-specific IDs seed
   - 1058 EXIF, 1060 XMP
   - 2000–2997 Paths (enregistrements de 26 octets)
   - 4000–4999 ressources de plug-ins
4. Layer and Mask Information Section
   - Layer info : layer count (négatif = transparence du fusionné dans
     le premier canal alpha), Layer records, puis Channel image data
   - Layer record : rectangle top,left,bottom,right ; canaux (id + taille) ;
     signature "8BIM" + clé de fusion (4 caractères) ; opacité 0..255 ;
     clipping ; flags (visibilité bit 1, etc.) ; données de masque ;
     plages de fusion (blend-if) ; nom Pascal ; blocs Additionnels
   - Canaux : 0=R, 1=G, 2=B, -1=transparence, -2=masque utilisateur,
     -3=masque utilisateur réel ; compression 0=Raw, 1=RLE/PackBits,
     2=ZIP sans prédiction, 3=ZIP avec prédiction
   - Additional Layer Information : blocs "8BIM"/"8B64" + clé 4 chars + longueur
     (u32, ou u64 pour certaines clés en PSB) : luni (nom Unicode), lsct
     (groupes), lyid (id), lfx2/lrFX (effets), TySh (texte), SoLd/PlLd/lnk2
     (objets dynamiques), vmsk/vsms/vogk (masques vectoriels), clés de réglage
     (brit, levl, curv, expA, vibA, hue2, blnc, blwh, phfl, mixr, clrL, nvrt,
     post, thrs, grdm, selc, SoCo, GdFl, PtFl…)
   - Global layer mask info + blocs additionnels globaux
5. Image Data Section
   - Image fusionnée (composite) compressée (même modes 0..3) ;
     optionnelle si « Maximize Compatibility » est décochée
```

#### Points d'attention vérifiés dans les références

- **PSD vs PSB** : PSD est limité à 30 000 px par côté et ~2 Go ; PSB monte à 300 000 px et utilise des longueurs 64 bits pour certaines sections et blocs (`Layr`, `Lr16`, `Lr32`, `lnk2`, `FEid`, etc.). Pixelity plafonne déjà à 32 768 px et 100 Mpx : l'écriture Phase 2 reste en **PSD v1** ; la lecture PSB est un objectif Phase 3 dédié (garde-fous mémoire).
- **Groupes** : les groupes ne sont pas des records autonomes comme dans Pixelity ; ils sont matérialisés par des **section dividers** (`lsct` : 1/2 = début de dossier ouvert/fermé, 3 = fin de dossier) et un marqueur supplémentaire au niveau global. La conversion arbre Pixelity (`depth`) ↔ séquence PSD est un point de bug classique à couvrir par tests.
- **Ordre** : les records PSD sont stockés du **bas vers le haut** ; Pixelity stocke du haut vers le bas.
- **Noms** : nom Pascal limité/encodé pour les anciens lecteurs + bloc `luni` (UTF-16BE) pour les noms Unicode. Pixelity autorise l'UTF-8 : écrire les deux est indispensable.
- **IDs** : `lyid` est un `u32` ; les IDs Pixelity sont des chaînes (`l-1`, `adj-…`, etc.). Il faut une table de correspondance stable **pendant la conversion** ; le `.pixelity` maître garde ses propres IDs, et un éventuel bloc privé PSD optionnel pourrait la conserver si un aller-retour PSD était ajouté plus tard.
- **Couleur/alpha** : les canaux de calque PSD stockent typiquement RGB + transparence `-1` en alpha **droit** (non prémultiplié), ce qui correspond au stockage Pixelity ; les canaux du fusionné et le signe du layer count déterminent la transparence du composite.
- **Compression** : RLE/PackBits est le format d'écriture le plus universellement relu ; Raw est trivial ; ZIP/prédiction horizontale est utile en lecture et pour la taille. `flate2` est déjà présent dans `pixelity-io`, `zip` aussi, mais un parseur PSD dédié est nécessaire.
- **Blocs inconnus** : la spécification et PhotoCraft insistent sur la conservation des blocs inconnus pour le round-trip ; en Phase 3, un PSD non modifié doit pouvoir être relu sans perdre ce que Pixelity ne comprend pas (au minimum dans un modèle de blocs bruts conservés).

### 3.2 Écosystème open source et enseignements

| Projet | Licence | Langage / rôle | Ce qu'il apporte | Limites / précautions |
|---|---|---|---|---|
| **PhotoCraft** (`storytold/photocraft`) | MIT OR Apache-2.0 (code) ; marque non couverte | Rust, éditeur Photoshop-like clean-room | Crate PSD/PSB dédié (`craft-psd`) sans dépendance à son modèle document ; lecture+écriture ; lazy decode ; blocs inconnus ré-émis ; parseur de descripteurs `ActionDescriptor`/OSType et d'`EngineData` ; niveaux de fidélité 1→7 ; corpus d'oracles Photoshop (`storytold/photocraft-corpus`, 260 PSD Photoshop 2026) et corpus psd-tools/ag-psd ; README annonce 307/309 fichiers psd-tools et 169/170 mixtes ag-psd/psd-tools avec rendu identique après ré-enregistrement ; tests de round-trip, oracle composite, fuzzing | Très gros projet ; `craft-psd` est tiré de `storytold/craft-libs` par Git (rev épinglée), pas un crate crates.io autonome dans le Cargo.toml actuel ; edition 2024 / Rust 1.95 ; PhotoCraft se décrit comme early alpha et recommande `.pcraft` comme maître natif et PSD comme format d'échange ; ne pas copier sans respecter licences/NOTICE |
| **psd-tools** (Python) | MIT | Python, lecture/écriture bas niveau | Excellente référence de parsing et de structure ; lecture/écriture bas niveau PSD/PSB ; composition basique de calques pixel, remplissages, certains réglages ; exports NumPy/PIL ; **corpus de tests très utilisé** (dont PhotoCraft s'inspire) ; documentation claire des blocs | Édition limitée des calques texte/forme/smart object ; composition partielle des effets ; pas de rendu de polices ; pas adapté comme dépendance embarquée dans l'app Android |
| **ag-psd** (JS/TS) | MIT (avertissement : certains fichiers du dépôt hors licence ; coefficients CMYK issus de pdf.js Apache-2.0) | TypeScript, lecture/écriture | Référence de comportement très complète, y compris structures JS de calques, resources, texte, effets ; options de lecture `useRawData`, budgets mémoire, avertissements sur fichiers malveillants ; corpus de tests | Ne lit pas Multichannel/Duotone/Lab ; CMYK approximatif sans profil embarqué ; pas d'écriture 16/32 bits ; support patterns partiel ; texte incomplet (redraw, styles de paragraphe) ; ne recalcule ni composite ni calques après mutation ; avertit explicitement sur les risques DoS (canvas 300 000², couches déclarées énormes) |
| **GIMP** (plug-in PSD) | GPLv3 | C/C++, import/export | Comportement de référence pour import/export PSD/PSB, modes de fusion (legacy vs équivalents), calques de réglage et styles partiels, clipping paths, CMYK en lecture ; politique I/O « import tolérant, export strict » | Licence GPLv3 : **ne pas copier de code** dans un projet distribué sous licence permissive ; utiliser comme oracle comportemental et manuel ; tous les modes de fusion ne correspondent pas exactement |
| **Krita** (plug-in PSD) | GPLv3 | C++, import/export | Import/export raster, modes de fusion, groupes, styles, vecteurs, texte (5.3), masques vectoriels/guides (5.3) ; documentation explicite : PSD est un format interne, « needs to be reverse engineered », aucun tiers ne peut le supporter à 100 % ; recommande ORA/TIFF en échange | GPLv3 : pas de copie de code ; ne pas promettre une compatibilité 100 % ; les différences texte/ajustements/smart objects sont documentées |
| **crate Rust `psd`** (`chinedufn/psd`) | MIT OR Apache-2.0 | Rust, lecture | API simple de parsing PSD, utilisable pour prototypage rapide | Version 0.3.5 (janv. 2024), ~2 400 lignes, lecture seule et périmètre limité ; insuffisant pour écriture et corpus complet |
| **Spécification Adobe** | Document public (nov. 2019) | Référence normative | Description des 5 sections, enregistrements de calques, blocs additionnels, ressources, chemins, formats de fichiers additionnels (curves, levels, etc.) | Document incomplet sur certains comportements (ex. EngineData, sémantique de rendu, versions récentes) ; ne décrit pas comment interpréter les données, seulement leur format |

> **Photopea** est souvent cité comme éditeur PSD performant, mais c'est un service **non open source** : il peut servir de cible de test/interopérabilité, pas de source de code ou d'analyse interne.

### 3.3 Enseignements à reprendre dans le plan

1. **Séparer format-level et modèle documentaire** : comme `craft-psd` chez PhotoCraft, un module PSD autonome (octets ↔ modèle de blocs typés + blocs bruts) est plus testable qu'un parseur directement branché sur `SessionArchive`. La projection `SessionArchive ↔ PsdDocument` vit à côté, dans `pixelity-io`.
2. **PSD comme format d'échange, pas comme stockage natif** : PhotoCraft lui-même garde `.pcraft` comme maître sans perte, Krita recommande `.kra`/`.ora`, et GIMP garde XCF. Pixelity applique le même principe : **`.pixelity` est le maître natif sans perte**, et le support Adobe est techniquement un **convertisseur `.pixelity` ↔ `.psd`**, pas le format de stockage natif.
3. **Oracle composite** : un PSD enregistré avec « Maximize Compatibility » contient le rendu de Photoshop lui-même. Comparer le rendu Pixelity des calques au composite embarqué (ΔE00/SSIM/PSNR, metrics déjà présents dans `pixelity-core::metrics`) donne une suite de conformité gratuite et objective.
4. **Blocs inconnus** : les conserver en lecture/écriture (au moins en Phase 3) évite de casser des fonctionnalités non modélisées (3D, vidéo, plugins, versions récentes).
5. **Sécurité dès le parseur** : ne jamais faire confiance aux dimensions/rectangles/longueurs déclarées ; borner avant allocation ; parcours itératif ou profondeur bornée ; fuzzing ; refus typé sans panique. ag-psd documente précisément les pièges (canvas 300 000², couches hors canvas, taille mémoire non limitée par défaut).
6. **Licences** : PhotoCraft/craft-psd, psd-tools, ag-psd et crate `psd` sont compatibles avec la politique permissive de `core/deny.toml` (MIT/Apache/BSD) ; GIMP et Krita sont GPLv3, à traiter uniquement comme références comportementales et outils de validation manuelle. Toute réutilisation de code PhotoCraft doit porter ses notices MIT/Apache et être validée par `cargo deny`.

### 3.4 Options d'implémentation et recommandation

| Option | Avantages | Inconvénients | Verdict |
|---|---|---|---|
| **A — `craft-psd` en dépendance Git** | Code PSD/PSB déjà très complet, testé sur corpus | Interdit par `deny.toml` (`allow-git = []`) ; non publié sur crates.io ; entraîne craft-libs / edition 2024 / Rust 1.95 ; surface de dépendances et suivi de rev ; adaptation au modèle Pixelity à faire quand même | **Non recommandé tel quel** |
| **B — Vendoriser/forker `craft-psd`** | Accélère fortement Phase 1/3 (parseurs descriptors/EngineData, blocs, compression) ; licence MIT/Apache compatible ; autonome car sans dépendance workspace | Taille de code à intégrer/auditer ; dépendances internes éventuelles à isoler ; suivi des correctifs amont ; règle `unsafe_code = forbid` à vérifier ; test architecture à mettre à jour | **À évaluer en spike Phase 1** (timeboxé) |
| **C — Module PSD propre dans `pixelity-io`** | Contrôle total, cohérent avec l'architecture hexagonale et les limites Pixelity, pas de nouvelle dépendance externe hors `flate2`/`zip` déjà présents, licence propre | Temps de développement plus long (format, descriptors, EngineData, compression/ZIP/prediction, écriture) ; risque d'oublis sur cas réels | **Recommandé comme cible**, en réutilisant les enseignements et éventuellement des portions vendorisées validées |
| **D — S'appuyer sur un outil externe (ImageMagick, GIMP CLI…)** | Prototypage rapide | Dépendance lourde, GPL pour GIMP, pas de round-trip calques/contrôles, inadapté Android/embarqué | **Exclu** |

**Recommandation Phase 1** : lancer un spike de 3–5 jours comparant B et C sur un échantillon de 20 PSD (raster, groupes, masques, texte, réglages, smart objects, 16 bits, CMYK). Décider ensuite :
- si `craft-psd` vendorisé passe `cargo deny`, `cargo clippy -D warnings`, `#![forbid(unsafe_code)]` et la règle d'architecture, l'utiliser comme socle bas niveau et écrire uniquement la projection Pixelity ;
- sinon écrire `pixelity-io::psd` modulaire à partir de la spécification Adobe, en réutilisant les idées et les fixtures de test.

### 3.5 Livrables Phase 1

- [ ] **ADR-0036 — « Format natif `.pixelity` et convertisseur PSD »** (renommage `.imgn` → `.pixelity`, schéma/version, rétrocompatibilité `.imgn`, WAL/récents, conversion `.pixelity` → `.psd` limitée aux capacités Pixelity).
- [ ] **ADR-0037 — « Convertisseur d'import PSD → `.pixelity` et politique de conversion destructive »** (niveaux de fidélité, rapport d'import, autorisation utilisateur, blocs inconnus).
- [ ] **Spike parser/écriture** : décision B/C documentée avec mesures (temps de parsing, taille binaire, dépendances, licences).
- [ ] **Matrice de capacités** Pixelity ↔ PSD (reprendre §2.2 et §5.2/§6.2, la figer comme source de vérité).
- [ ] **Corpus de test** épinglé par commit + SHA-256 (ne pas versionner les gros fichiers) :
      - `storytold/photocraft-corpus` (oracles Photoshop 2026, MIT/Apache) ;
      - fixtures du dépôt `psd-tools` (MIT) ;
      - fixtures `ag-psd` (MIT, vérifier la licence des images incluses) ;
      - fixtures synthétiques Pixelity générées par les tests.
- [ ] **Harnais de comparaison** : parseur de référence (psd-tools/ag-psd en outil de développement hors runtime) + comparaison du rendu Pixelity au composite embarqué.
- [ ] **Liste des codes d'erreur PSD** : `invalid_psd`, `unsupported_psd_feature`, `psd_too_large`, `psd_corrupt`, `psd_conversion_required`, `psd_missing_composite`… alignée sur `IoError`/`PixelityError`.
- [ ] **Inventaire des fichiers à modifier** (§8) et estimation détaillée par sous-tâche.
- [ ] **Spécification du format natif `.pixelity`** : confirmer que `.pixelity` est le conteneur `.imgn` renommé/versionné (ou préciser les évolutions de schéma), son MIME (`application/x-pixelity`), sa migration depuis `.imgn` et son rôle de sortie unique du convertisseur PSD.
- [ ] **Définition du contrat de conversion** : entrées/sorties du convertisseur (`psd_to_pixelity`, `pixelity_to_psd`), options, rapport, codes d'erreur, limites de sécurité.

**Critère de sortie Phase 1** : les ADR sont relues, le spike a produit un parseur capable de lire l'en-tête, les ressources, les calques et le composite des fixtures choisies, et la décision d'implémentation est prise. Aucun changement de comportement utilisateur.

---

## 3.6 Phase 1.5 — Phase préalable au convertisseur : consolidation du modèle Pixelity

**Statut** : **à exécuter après la Phase 1 et avant tout développement du convertisseur PSD (lots P2.x et P3.x)**. L'analyse et le spike de la Phase 1 peuvent avancer en parallèle, mais aucun code de convertisseur PSD ne doit être démarré avant le jalon de sortie de cette phase.

**Objectif** : corriger les limites structurelles de Pixelity qui obligeraient sinon le convertisseur PSD à aplatir presque tous les PSD réels ou à produire des couleurs/rendus faux. Le convertisseur doit se concentrer sur le format PSD (parseur, blocs, compression, mapping), pas compenser des manques du domaine Pixelity.

### 3.6.1 Priorités P0 — bloquants avant le convertisseur

| Priorité | Fonctionnalité à implémenter dans Pixelity | Pourquoi c'est bloquant pour PSD | Fichiers / modules impactés |
|---|---|---|---|
| **P0-1** | **Profil ICC réel et fidélité couleur** : conserver les octets ICC bruts dans `Document`/`SessionArchive`/`.pixelity`, gérer les profils arbitraires via `pixelity-color` (lcms2), exposer l'ICC source/cible et la profondeur déclarée | `Document` ne stocke aujourd'hui que `color_space: String` (un des 5 libellés) ; les octets ICC d'un PSD ne sont pas conservés dans `SessionArchive`. Impossible de restituer correctement un PSD avec profil embarqué ni de réécrire la ressource PSD 1039 sans dérive colorimétrique | `document.rs`, `archive.rs`, `imgn.rs` (manifeste `.pixelity`), `pixelity-color`, UI profils, rendu |
| **P0-2** | **Réglages compatibles PSD** : courbes à vrais points de contrôle par canal (au lieu de noir/blanc + courbe en S), niveaux par canal, exposition/offset/gamma, teinte/saturation par plages, vibrance, balance couleur, mélangeur de canaux, noir & blanc, inversion | Les paramètres actuels de `adjustment_descriptors` ne correspondent pas aux blocs PSD (`curv`, `levl`, `expA`, `hue2`, `vibA`, `blnc`, `mixr`, `blwh`, `nvrt`). Sans cela, le convertisseur devra baker presque tous les calques de réglage PSD en raster | `adjustments.rs`, `adjustment_descriptors.rs`, rendu CPU/GPU, contrôles, archive `.pixelity`, tests golden |
| **P0-3** | **Sémantique de calque PSD manquante** : `clipping` (masque écrêté), opacité de remplissage distincte de l'opacité, paramètres de masque PSD (densité, plume, inversion, lien/désactivation), verrouillages multiples (transparence/position…) | Ces réglages sont très courants dans les PSD ; sans eux, les renderings divergent ou il faut aplatir les groupes/calques concernés, et l'export PSD ne peut pas les représenter | `layer.rs`, `tree.rs`, `render.rs`, rendu CPU et GPU (parité), archive `.pixelity`, UI calques |
| **P0-4** | **Calques de contenu PSD** : `LayerKind::Fill` (couleur unie, dégradé, motif plus tard), **masque vectoriel attaché à un calque**, au minimum couleur unie + dégradé + masque vectoriel éditable | Les formes PSD sont souvent des calques de remplissage (`SoCo`/`GdFl`) avec masque vectoriel (`vmsk`/`vsms`). Pixelity n'a ni calque de remplissage ni masque vectoriel sur calque : sans cela, les PSD de design perdent leurs formes éditables et sont rasterisés | `layer.rs`, `vector.rs`, `styles.rs`, rendu CPU/GPU, archive `.pixelity`, UI calques/styles |

**Règle de conception** : toutes les évolutions de modèle de cette phase doivent être **additives dans le manifeste `.pixelity`** (champs `serde(default)`, compatibilité `.imgn`/`.pixelity` 1.0 conservée) et couvertes par des **goldens + tests de parité CPU/GPU** (ΔE00/SSIM/PSNR selon les cas) avant d'être utilisées par le convertisseur.

### 3.6.2 Priorités P1 — fortement souhaitables (conditionnelles au périmètre d'édition PSD)

| Fonctionnalité | Intérêt PSD | Repli si reportée après le convertisseur | Condition |
|---|---|---|---|
| **Styles de calque étendus** : ombre interne, lueur externe/interne, incrustation couleur/dégradé/motif, biseau, satin, contours multiples | Très fréquents dans les maquettes ; `LayerStyle` ne couvre aujourd'hui que contour, ombres portées et remplissage | Baker les effets dans un proxy raster + avertissement | À faire avant si l'objectif est l'édition PSD des styles ; sinon acceptable en conversion destructive Phase 3 |
| **Texte riche** : plusieurs styles de caractères par calque, styles de paragraphe, texte vertical, déformation, OpenType | Les calques texte PSD sont rarement mono-style | Rasteriser le texte, édition perdue | À faire avant si l'édition de texte PSD est un objectif produit |
| **Vecteurs enrichis** : remplissages/contours multiples, motifs, opacité par trait, transformations avancées | Formes PSD complexes | Approximation ou rasterisation | Après P0-4 ou en parallèle |
| **`Dissolve`, blend-if / plages de fusion, knockout** | Moins universels mais présents dans certains PSD | `Dissolve` → Normal ; ignorer ou aplatir blend-if | Peut rester en conversion destructive Phase 3 |
| **Guides, grilles, canaux alpha nommés, sélections enregistrées, EXIF/XMP** | Confort et fidélité documentaire | Ignorer avec avertissement ; le convertisseur laisse tomber | P2, pas bloquant |

### 3.6.3 Hors périmètre avant le convertisseur (P2)

À ne **pas** entreprendre avant le convertisseur, sous peine de retarder fortement le support PSD :

- **Pipeline natif 16/32 bits, CMYK, Lab, Indexed, Bitmap, Duotone, Multichannel** : conversion destructive en 8 bits RGB/sRGB par le convertisseur (via ICC + lcms2) avec avertissement, ou fallback image fusionnée.
- **Smart objects, filtres dynamiques, objets 3D, vidéo, compositions de calques, plugins** : aplatissement en raster avec rapport d'import.
- **PSB 300 000 px** : conserver les limites actuelles (32 768 px / 100 Mpx), refuser proprement, étendre plus tard.
- **Moteur de texte/rendu strictement identique à Photoshop** : viser un rendu proche avec avertissement de polices, ou rasteriser.

### 3.6.4 Ce que Pixelity possède déjà et qui n'est pas à refaire

- Calques raster, groupes, ordre, visibilité, opacité, 27 modes de fusion (tous les modes PSD sauf `Dissolve`).
- Masques bitmap, transformations affines, composition CPU/GPU avec parité testée.
- Calques vectoriels simples, texte mono-style, styles partiels, réglages/effets non destructifs existants (à étendre en P0-2).
- Écriture atomique `.pixelity` et architecture hexagonale propre.

### 3.6.5 Découpage en lots de la phase préalable

| Lot | Contenu | Dépendances |
|---|---|---|
| **PP.1** | ICC/couleur : ICC brut dans `Document`/`SessionArchive`/`.pixelity`, profils arbitraires lcms2, profondeur/type couleur déclarés, tests ΔE00 — ✅ fait : stockage ICC brut + persistance `.pixelity` + helpers lcms2 `convert_icc_rgba8`/`convert_to_icc_rgba8`/`convert_icc_to_icc_rgba8`/`validate_icc` + conversion à l'import d'un ICC arbitraire vers sRGB (ICC invalide toléré) + export PNG/JPEG/WebP/TIFF avec ICC cible embarqué (`iCCP`/`APP2`/`VP8X`+`ICCP`/tag TIFF 34675) + `SessionHandle::export_document_bytes_with_icc` (ICC brut cible arbitraire, FRB) + corpus ΔE00 élargi (2600 pixels, 25 paires de profils, ICC arbitraires) ; limites hors P0 : profils Gray arbitraires interprétés via la référence catalogue, 16/32 bits/CMYK/Lab hors Phase 1.5 | Phase 1 |
| **PP.2** | Réglages compatibles PSD : modèle de paramètres + rendu CPU/GPU + contrôles/UI pour courbes à points, niveaux, exposition, Hue/Sat, Vibrance, Balance, Mixer, B&W, Invert — ✅ fait : contrôles structurés `psd.curves.*`, `psd.levels.*`, `psd.hsl.*`, `psd.mixer.*`, `psd.colorBalance.*`, `psd.bw.*` dans `ControlStore` + rendu CPU/GPU (LUT) + tests ; éditeurs UI `PsdAdjustmentEditors` dans le panneau Réglages (courbes à points par canal avec ajout/suppression, niveaux 4 canaux, HSL maître+6 plages, mélangeur 3×3/gris/mono, étalonnage 3 plages, noir et blanc 6 plages) + capacité `SetControls`/`removeControl` (Rust/FFI/Dart/FRB) et tests widget/Rust ; goldens dédiés PP.2 ajoutés (`pp2_psd_*` : courbes, niveaux, HSL, mixer matrice/mono, étalonnage, B&W + assertions analytiques) ; presse-papiers des réglages étendu aux clés `psd.*` (copier/coller avec remplacement des clés cibles obsolètes, presets/brouillons conservés, test FFI) ; confort restant hors critère : glisser-déposer des points sur le graphe | PP.1 (si conversion profil) |
| **PP.3** | Sémantique de calque PSD : clipping, opacité de remplissage, densité/plume/inversion/lien des masques, verrouillages multiples ; archive additive + parité CPU/GPU — ✅ fait : champs modèle/archive/DTO/Dart, opacité de remplissage, paramètres de masque, verrouillages, clipping rendu CPU et GPU (parité headless) ; commandes session `SetLayerFillOpacity`/`SetLayerClipping`/`SetLayerMaskSettings` + API FFI/Dart + menu de calque UI (opacité de remplissage, écrêtage, dialogue masque bitmap densité/plume/inversion/lien/désactivation) ; clipping GPU implémenté (`RenderNode::Clipped`/`Flat`, masque alpha de la base, parité CPU/GPU headless) ; opacité de remplissage séparée des styles/effets (contenu atténué avant styles/effets, styles/effets à pleine vigueur, caches invalidés, parité CPU/GPU `parite_fill_opacity_avec_styles_effets_fill_et_clipping`, tests `pp3_fill_opacity_styles`) | Phase 1 |
| **PP.4** | Calques de remplissage couleur/dégradé + masques vectoriels sur calque, rendu et UI — ✅ fait : `LayerKind::Fill` + `Layer.fill` + `Layer.vector_mask` (modèle, arbre, manifeste `.pixelity`, DTO FFI, Dart), rendu CPU via rastérisation vectorielle, parité GPU, export SVG, tests CPU/archive/GPU ; commandes session `AddFillLayer`/`SetLayerFill`/`SetLayerVectorMask` + API FFI/Dart + entrée « Remplissage » dans le dialogue d'ajout de calque ; éditeur UI `FillLayerEditor` (uni/linéaire/radial, couleurs/angle/centre/rayon, masque rectangle/ellipse/aucun) accessible depuis le panneau Styles, la pilule de sélection et le menu de calque ; masque vectoriel générique appliqué aux calques non-Fill (Raster/Vector/Text/Group/Adjustment) en CPU et GPU via masques préparés/rastérisés et cache, avec multiplication masque bitmap × vectoriel, densité/plume/inversion/désactivation et tests CPU/parité GPU ; éditeur de remplissage avancé (dégradés > 2 arrêts avec ajout/suppression/offset/couleur, géométrie du masque rectangle/ellipse x/y/largeur/hauteur, masque personnalisé préservé) ; export SVG des masques (vectoriels via `clipPath`/`mask` avec inversion/densité, bitmap via `<mask>`+image PNG base64, combinaison bitmap × vectoriel, groupes ; plume ignorée) ; confort restant hors critère : édition de nœuds d'un tracé personnalisé, motif raster à terme | PP.3 |
| **PP.5** (P1 conditionnel) | Styles de calque étendus, texte riche, vecteurs enrichis selon le périmètre produit retenu — ✅ fait : `LayerStyle` étendu (`strokes` multiples, `inner_shadows`, `outer_glow`, `inner_glow`, `bevel`, `satin`, `fill` conservé) rendu CPU/GPU (parité `parite_styles_etendus`, 8 tests `pp5_extended_styles`), archive/FFI/Dart/UI Styles + `extended_styles_test` ; UI texte riche `RichTextControls` (plages UTF-16 `characterRuns`/`paragraphRuns`, fusion/découpage, suppression, 6 tests `rich_text_ui_test`) ; `VectorData` multi-`fills`/multi-`strokes` + `PathStroke.opacity` rendu CPU/GPU (parité `parite_vecteurs_enrichis`), archive/SVG/FFI/Dart (tests `enriched_vectors`, `imgn`, `svg_masks`, `pp5_enriched_vectors`). Limites : motifs/pattern hors modèle (repli proxy/avertissement convertisseur), satin/biseau procéduraux, SVG des styles étendus non exporté, édition UI multi-remplissages/contours non complète, sélection canvas native de plage texte non exposée | PP.2–PP.4 |
| **PP.6** | Tests de sortie : goldens, parité CPU/GPU, aller-retour `.pixelity`/`.imgn`, mise à jour ADR-0036/0037, matrice de capacités — ✅ fait : ADR-0036/0037, docs FEATURES/ARCHITECTURE/PARITY/M6/README et matrice §15, `tools/parity_status.json` + `docs/PARITY.md` synchronisés (`gen_parity --check`), goldens PP.2 + corpus ΔE00, parités GPU headless, revue de sortie Phase 1.5 réalisée et jalon « Go convertisseur » validé (convertisseur non encore implémenté) | PP.1–PP.4 (+ PP.5 retenu) |

### 3.6.6 Critères de sortie de la Phase 1.5

- [x] **P0-1 fermé** : un document avec profil ICC arbitraire conserve ses octets ICC dans `.pixelity` ; un aller-retour import/export conserve le profil et respecte un seuil ΔE00 documenté (tests `pixelity-color` + `export_avec_icc_arbitraire_*`, ΔE00 moyen ≤ 0,004).
- [x] **P0-2 fermé** : les réglages PSD ciblés sont représentables, éditables dans l'UI et rendus à l'identique par CPU/GPU sur les goldens dédiés (7 goldens `pp2_psd_*` + assertions analytiques + parités GPU headless PSD).
  - 🟡 2026-12-25 : contrôles `psd.*` structurés + résolveur/rendu CPU/LUT GPU + éditeurs UI `PsdAdjustmentEditors` (courbes à points, niveaux, HSL, mélangeur, étalonnage, B&W) + capacité `SetControls`/`removeControl` + tests widget/Rust ; goldens dédiés ajoutés (`pp2_psd_*`, 7 PNG + assertions analytiques) ; presse-papiers des clés `psd.*` implémenté et testé ; reste le glisser-déposer des points sur le graphe.
- [x] **P0-3 fermé** : clipping, opacité de remplissage et paramètres de masque sont sérialisés et rendus correctement (tests CPU/GPU, archive, séparation opacité de remplissage/styles/effets).
  - 🟡 2026-12-25 : `fill_opacity`, `clipping`, `mask_density`, `mask_feather`, `mask_inverted`, `mask_linked`, `mask_disabled`, `lock_transparency`, `lock_position` ajoutés au modèle, au manifeste `.pixelity`, au DTO FFI et à `PixelityLayer` ; opacité de remplissage + paramètres de masque rendus CPU et GPU (test de parité headless) ; clipping rendu CPU et GPU (grappes `Clipped`/`Flat`, masque alpha de la base, parité headless) ; UI d'édition des champs (opacité de remplissage, écrêtage, paramètres du masque bitmap) ajoutée via le menu de calque ; reste : interaction fine opacité de remplissage/styles.
- 🟡 **PP.2 partiel 2026-12-25** : courbes PSD à points par canal (`psd.curves.<rgb|red|green|blue>.<i>.{x,y}`), niveaux PSD par canal (`psd.levels.<rgb|red|green|blue>.<inBlack|inWhite|gamma|outBlack|outWhite>`), HSL PSD maître + six plages (`psd.hsl.*`), mélangeur de canaux PSD matrice RVB + gris monochrome (`psd.mixer.*`), étalonnage PSD ombres/moyens tons/hautes lumières (`psd.colorBalance.*`) et noir et blanc PSD six plages (`psd.bw.*`) ajoutés au résolveur d'`AdjustmentOp` et rendus dans le chemin CPU/LUT GPU ; tests unitaires et test de parité GPU headless ajoutés ; sérialisation `.pixelity` générique via `ControlStore` couverte.
- [x] **P0-4 fermé** : les calques de remplissage couleur/dégradé et les masques vectoriels sont créables, éditables, sérialisés et rendus (CPU/GPU, SVG, UI, archive, parité headless).
  - 🟡 2026-12-25 : `LayerKind::Fill`, `fill` (uni/linéaire/radial) et `vector_mask` ajoutés au modèle, à l'arbre de rendu, au manifeste `.pixelity`, au DTO FFI et à `PixelityLayer` ; rendu CPU/GPU (dégradé borné par masque vectoriel, transformations, opacité de remplissage), export SVG et tests d'archive/parité ajoutés ; commandes de session/FFI/Dart (`AddFillLayer`, `SetLayerFill`, `SetLayerVectorMask`) et création d'un calque de remplissage depuis le dialogue d'ajout UI ajoutées ; éditeur UI complet (`FillLayerEditor`) avec couleur/dégradés et masque vectoriel rectangle/ellipse/aucun intégré au panneau Styles, à la pilule de sélection et au menu de calque, testé par widgets ; masque vectoriel générique sur calques non-Fill rendu CPU/GPU avec parité headless (bitmap × vectoriel, densité/plume/inversion/désactivation) ; éditeur avancé (dégradés > 2 arrêts, géométrie de masque rectangle/ellipse éditable, masque personnalisé préservé) ; export SVG des masques livré (`clipPath`/`mask`, inversion/densité, bitmap base64, groupes, combinaisons) ; reste l'édition de nœuds d'un tracé personnalisé et le motif raster.
- [x] **PP.6 fermé** : les tests de non-régression `.pixelity`/`.imgn` et la parité 141/141 restent verts ; la matrice de capacités est mise à jour.
  - ✅ 2026-12-25 : ADR-0036/0037 rédigées, docs FEATURES/ARCHITECTURE/PARITY/M6/README synchronisées, `tools/parity_status.json` et `docs/PARITY.md` à jour (`node tools/gen_parity.mjs --check` ✅), goldens PP.2 et corpus ΔE00 ajoutés, validations Rust/Flutter complètes vertes, PP.5 (styles étendus, texte riche, vecteurs enrichis) livré et testé. Revue de sortie de Phase 1.5 réalisée.
- [x] **Jalon « Go convertisseur »** : revue explicite de sortie de Phase 1.5 ; aucun lot P2.x/P3.x n'a démarré avant ce jalon.
  - ✅ 2026-12-25 : prérequis P0-1 à P0-4 et PP.5 complétés et testés, PP.6/documentation réalisés ; jalon validé. Aucun code du convertisseur PSD (`P2.x`/`P3.x`) n'a été écrit ; les lots Phase 2/3 peuvent démarrer.

---

## 4. Phase 2 — Format natif `.pixelity` et convertisseur d'export `.pixelity` → `.psd`

> **Prérequis** : Phase 1.5 terminée (jalon « Go convertisseur »). Les fonctionnalités P0 doivent être disponibles dans le domaine, le rendu et `.pixelity` avant d'écrire le convertisseur d'export.

**Objectif** : faire de `.pixelity` le format natif de sauvegarde par défaut (sans perte), et fournir un **convertisseur d'export** produisant un PSD conforme à la structure Adobe, limité au sous-ensemble que Pixelity sait projeter. Le PSD exporté est une **copie de compatibilité destinée aux autres logiciels**, pas le maître Pixelity.

### 4.1 Format natif `.pixelity`

| Élément | Décision Phase 2 |
|---|---|
| Extension | **`.pixelity`** — extension canonique du système natif et format de sauvegarde par défaut |
| MIME | `application/x-pixelity` (ancien `.imgn` : `application/x-imgn` accepté en lecture) |
| Conteneur | Évolution directe du conteneur `.imgn` : ZIP64 versionné, `manifest.json` lisible, tuiles `.imgnr` 256² RGBA8 non prémultipliées, DEFLATE, ordre déterministe, écriture atomique |
| Schéma | `schema_version` MAJOR.MINOR ; recommandation : conserver la structure `1.0` du conteneur sous la nouvelle extension (ou publier un `1.1` additif si des métadonnées `native_format` sont ajoutées), avec lecture des archives `.imgn` `1.0` existantes |
| Rôle | **Source de vérité sans perte** : document, calques, contenu COW, masques, réglages, contrôles, effets, styles, texte/vecteur, recadrage, sélection, transformations, profil, dimensions source |
| Sauvegarde par défaut | Oui : `Enregistrer` écrit `.pixelity` |
| WAL / récents | Instantanés internes en `.pixelity` (ex. `autosave.pixelity.wal`, `recents/recent-N.pixelity`) ; lecture rétrocompatible des anciens `autosave.imgn.wal` et `recent-N.imgn` |
| `.imgn` | Ancien format natif conservé **en lecture** (et éventuellement en « Enregistrer sous — format legacy ») ; toute nouvelle sauvegarde par défaut est `.pixelity` |

**Pourquoi `.pixelity` comme maître et PSD comme convertisseur ?**
- `.psd` ne peut pas représenter sans perte les 31 effets M8, les contrôles M5, le recadrage non destructif, la sélection, les transformations libres, etc. En faire le format de sauvegarde par défaut obligerait soit à perdre du travail, soit à embarquer un bloc privé propriétaire dans chaque PSD.
- En gardant `.pixelity` comme maître natif, le PSD reste un **format d'échange standard** : le convertisseur produit un fichier lisible par Adobe/PhotoCraft/GIMP/Krita, avec des proxies raster explicites et des avertissements sur les limites, sans polluer le PSD avec des blocs propriétaires.
- Un bloc privé Pixelity dans le PSD n'est **pas nécessaire** et n'est **pas écrit par défaut**. Il pourra être étudié plus tard comme option explicite si un besoin d'aller-retour PSD non modifié apparaît.

### 4.2 Structure du PSD produit par le convertisseur d'export (`.pixelity` → `.psd`)

| Élément PSD | Valeur Phase 2 | Notes / information non représentable (restée dans `.pixelity`) |
|---|---|---|
| Signature / version | `8BPS`, version 1 (PSD) | PSB différé (Phase 3/ultérieur) ; largeur/hauteur max 30 000 px PSD, ou erreur/avertissement clair si dépassement (Pixelity autorise 32 768) |
| Canaux / profondeur / mode | 3 ou 4 canaux composite, **8 bits**, **RGB (3)** | Pas de 16/32 bits ni CMYK/Lab en écriture Phase 2 ; profil document → ICC 1039 et/ou conversion documentée |
| Ressource 1005 | DPI du document en fixed 16.16 | Unités pixels/pouce |
| Ressource 1039 | ICC du profil document si profil RGB du catalogue (`pixelity_color::icc_bytes`) | Si profil `Niveaux de gris` ou inconnu : écrire RGB avec conversion/avertissement ; le profil d'origine exact reste dans `.pixelity` |
| Ressource 1036 | Vignette JPEG RGB optionnelle | Utile pour explorateurs/Adobe Bridge ; peut être ajoutée après le MVP |
| Ressource 1024 | Index du calque actif (0 = bas) | Dérivé de `selected_layer` |
| Ressource 1058/1060 | EXIF/XMP optionnels | Pixelity ne conserve pas EXIF dans `SessionArchive` aujourd'hui ; différer ou écrire XMP minimal |
| Nombre de calques | Négatif si transparence du fusionné dans le premier canal alpha | À tester avec Photoshop/PhotoCraft/Krita |
| Enregistrements de calques | Un par calque Pixelity, **ordre bas → haut**, groupes via `lsct` | `luni` (UTF-16BE) systématique + nom Pascal de secours dans la limite de longueur ; `lyid` séquentiel stable |
| Canaux de calque | R, G, B + transparence `-1` (straight alpha) | Masque utilisateur `-2` (et `-3` si nécessaire) pour `content.masks` ; rectangle du calque calé sur le contenu ; pixels hors calque transparents |
| Compression | **RLE/PackBits** par défaut (Raw pour tests) | Prédiction/ZIP en écriture pourra être ajouté si les tests de compatibilité le permettent ; la lecture Phase 3 gère 0/1/2/3 |
| Modes de fusion | Clé 4 caractères (table §5.3) | `Traversant` → `pass` uniquement sur les groupes ; `Dissolve` jamais émis |
| Opacité | `round(opacité * 255)` | Quantification 8 bits de la copie PSD ; la valeur exacte `f32` reste dans `.pixelity` |
| Transformation | Aplatie dans les pixels du calque pour la projection Adobe | L'affine exact et le caractère non destructif restent dans `.pixelity` |
| Recadrage | Document écrit aux dimensions de sortie recadrées ; calques projetés dans ce repère | `CropSpec`, dimensions source et pixels hors cadre restent dans `.pixelity` ; la copie PSD perd les pixels hors cadre |
| Image fusionnée | **Toujours écrite** (équivalent « Maximize Compatibility ») à partir de `render_document()` | Permet aperçu, fallback d'import Phase 3, oracle de comparaison ; encoder dans le profil du document (voir gestion couleur) |
| Bloc privé Pixelity | **Non écrit par défaut** | Le maître sans perte est `.pixelity` ; un bloc optionnel pourra être envisagé ultérieurement sans être requis |

#### Projection des types de calques à l'export `.pixelity` → `.psd`

| Type Pixelity | Représentation PSD (convertisseur d'export) | Perte / limite de la copie PSD | Évolution possible |
|---|---|---|---|
| `Raster` sans transformation/crop complexe | Calque raster natif (canaux RGB + alpha, masque `-2`) | Aucune perte pixel au-delà de l'encodage PSD 8 bits | — |
| `Raster` avec transformation affine / recadrage actif | Pixels transformés/recadrés aplatis dans le rectangle PSD | Géométrie aplatie ; transformation non éditable dans le PSD ; original conservé dans `.pixelity` | Smart object plus tard si pertinent |
| `Group` | Groupe `lsct` (ouvert/fermé), propriétés groupe | `expanded`/métadonnées UI non PSD, conservés dans `.pixelity` | — |
| `Adjustment` | **Proxy raster** du calque de réglage rendu par Pixelity, ou calque de réglage natif pour les rares correspondances exactes | Non destructivité perdue dans la copie PSD (si proxy) ; originale dans `.pixelity` | Mapping natif progressif (invert, levels, exposure…) après tests d'oracle |
| `Vector` | **Proxy raster** de la forme rendue | Non éditable comme vecteur dans le PSD ; original dans `.pixelity` | Écriture de masques vectoriels/calques de remplissage PSD en itération ultérieure |
| `Text` | **Proxy raster** du texte rendu par le moteur de Pixelity | Texte non éditable dans le PSD ; original dans `.pixelity` | Écriture `TySh`/`EngineData` optionnelle plus tard, avec avertissements polices |
| Styles M7 | Proxy raster (ou effets PSD natifs pour contour/ombre/remplissage simple si validé) | Styles non éditables dans le PSD si proxy ; originaux dans `.pixelity` | Mapping `frameFX`/`DrSh`/`SoCo`/`GdFl` |
| Effets M8 | Proxy raster du calque avec effet ; pas d'écriture smart filter | Effets aplatis dans la copie PSD ; pile d'effets conservée dans `.pixelity` | Éventuel « bake » explicite ou smart filters plus tard |
| Masque bitmap | Canal `-2` du calque | Représentation native PSD | — |
| Sélection active | Non écrite dans PSD standard (ou canal alpha supplémentaire plus tard) | Sélection conservée uniquement dans `.pixelity` | — |

> **Principe important** : le convertisseur d'export doit produire un PSD **visible correctement dans Photoshop** (via les calques natifs et les proxies raster) tout en étant **explicitement une copie de compatibilité** : l'utilisateur est averti que les calques texte/vecteur/réglages/effets/styles sont aplatis en pixels dans le PSD et que le `.pixelity` d'origine reste le seul fichier sans perte. L'écriture native PSD de ces types est une amélioration incrémentale du convertisseur, pas un prérequis.

### 4.3 Renommage natif `.pixelity` et intégration du convertisseur PSD

| Aspect | Aujourd'hui | Cible Phase 2 |
|---|---|---|
| Bouton/menu Enregistrer | « Enregistrer (.imgn) » → `saveNativeDocument()` | **« Enregistrer (.pixelity) » par défaut** ; action secondaire « Enregistrer une copie de compatibilité Adobe (.psd) » / « Exporter en PSD » |
| FFI Rust | `save_native_document() -> Vec<u8>` (.imgn) | `save_native_document()` retourne les octets `.pixelity` (ou renommage `save_pixelity_document()`) ; **nouvelle API convertisseur** `export_psd_document(options: PsdExportOptionsDto) -> PsdExportResultDto { bytes, file_name, warnings }` ; **incrémenter `API_VERSION` vers 0.8.0**, régénérer les bindings FRB |
| Contrat Dart | `PixelitySession.saveNativeDocument()` | Méthode native `.pixelity` alignée dans `PixelitySessionBase`, `FfiSession`, `MockSession` ; méthode d'export PSD explicite avec retour des avertissements ; tests Dart/FFI mis à jour |
| Ouverture | Détection ZIP/`.imgn` → archive ; SVG ; sinon image | Détecter et lire `.pixelity` (ZIP/manifest) et `.imgn` legacy ; détecter `8BPS` / `.psd` (et `.psb` en Phase 3) **avant** `decode_image` et passer par le **convertisseur PSD → `.pixelity`** (Phase 3) ; SVG/image inchangés |
| Export plat | Feuille d'export avec entrée PSD « expérimentale » refusée | Retirer PSD de la liste des formats plats et le déplacer vers l'action « Exporter en PSD (compatibilité Adobe) » adossée au convertisseur de document ; l'export PNG/JPEG/WebP/TIFF/SVG reste inchangé |
| Nom de fichier / MIME | `.imgn`, `application/x-imgn` / `application/octet-stream` | **`.pixelity`, `application/x-pixelity`** par défaut ; `.psd`, `image/vnd.adobe.photoshop` pour la copie de compatibilité (accepter `image/x-psd`, `application/psd` à l'import) |
| Android SAF | `pickDocument` liste image/*, SVG, octet-stream, ZIP, `.imgn` | Ajouter `application/x-pixelity`, `image/vnd.adobe.photoshop`, `image/x-psd`, `application/psd` ; vérifier que `ACTION_CREATE_DOCUMENT` conserve les extensions `.pixelity` (défaut) et `.psd` (export) |
| Propriétés du document | « `.imgn` (conteneur ZIP versionné) » | « `.pixelity` (format natif Pixelity, conteneur ZIP versionné) » ; libellés l10n FR/EN ; l'export PSD affiche un résumé des pertes éventuelles |
| Récents | archives `.imgn` dans `recents/` | Écrire les instantanés internes en `.pixelity` (`recent-N.pixelity`) ; conserver la lecture des `recent-N.imgn` existants et les convertir/réécrire si besoin. Le nom affiché reste sans extension |
| WAL / autosave | charge utile `.imgn` | Écrire les instantanés `.pixelity` dans `autosave.pixelity.wal` (même en-tête/trames CRC ou schéma `IMGWAL2` documenté) ; détecter et récupérer l'ancien `autosave.imgn.wal` ; ne pas casser la reprise après crash |
| Documentation | README, ARCHITECTURE, M6, FEATURES, PARITY | Mettre à jour statut `.pixelity` natif, PSD/SVG convertis, ADR-0026 (statut `.imgn` legacy), ajouter ADR-0036/0037 ; corriger la dérive SVG |

**Compatibilité descendante** : tout `.imgn` existant doit continuer à s'ouvrir indéfiniment (lecture conservée, tests de non-régression). Un `.psd` exporté par Pixelity puis modifié par un autre logiciel reste ouvrable via le convertisseur d'import Phase 3, qui produit un document `.pixelity`.

### 4.4 Tests et critères d'acceptation Phase 2

- **Round-trip natif `.pixelity`** : `SessionArchive → write_pixelity → read_pixelity → SessionArchive` sans perte pour :
  - document, calques raster, groupes, ordre, visibilité, verrouillage, opacité, modes de fusion ;
  - masques bitmap ;
  - transformations, recadrage (y compris pixels hors cadre), sélection ;
  - calques texte/vecteur/styles, réglages/contrôles, effets M8 ;
  - propriétés exactes `f32` et IDs restaurés ;
  - **Pixels** : comparaison octet à octet des tuiles (budgets M6 existants conservés pour écriture/lecture 12 MP).
- **Rétrocompatibilité `.imgn`** : les archives `.imgn` existantes (y compris WAL/récents) se lisent toujours ; un `.imgn` réenregistré en `.pixelity` est équivalent.
- **Convertisseur `.pixelity` → `.psd`** :
  - le PSD généré est valide et s'ouvre sans avertissement bloquant dans PhotoCraft (CLI/app, validation automatisable en CI de développement), GIMP/Krita (smoke tests manuels ou scripts headless selon disponibilité), Photoshop/Photopea (campagne QA manuelle), et `psd-tools` (structure + calques + composite) comme contrôle CI ;
  - **oracle composite** : image fusionnée PSD == rendu `render_document()` de Pixelity (ou tolérance ΔE00 documentée si conversion de profil/quantification) ;
  - les proxies raster texte/vecteur/réglages/effets/styles correspondent visuellement au rendu Pixelity (seuils à définir) ;
  - le rapport d'export liste explicitement les fonctions non natives aplaties en proxies et les éventuelles conversions de profil ;
  - réimport du PSD exporté via le convertisseur Phase 3 : image équivalente, calques proxies présents, rapport de conversions cohérent.
- **Cas limites** : document vide, 1 calque, 100+ calques, groupes imbriqués, noms Unicode/très longs, canvas jusqu'à 30 000 px, alpha partiel, calques hors canvas, profil non sRGB, opacité 0/1, mode `Traversant` sur groupe.
- **Performance** (`io_bench` à étendre) : conserver les budgets `.pixelity` (12 MP écriture/lecture) ; budget indicatif export PSD 12 MP ≤ 1,5 s (hôte Apple M4, sans FFI ni SAF), à valider après mesures ; surveiller le coût du rendu composite + RLE/proxies.
- **Atomicité** : réutiliser le motif de `write_archive_file` (fichier temporaire même dossier, `sync_all`, `rename`) pour `.pixelity` et pour l'export `.psd` ; test d'échec d'écriture qui préserve l'ancien fichier. SAF/Android conserve ses limites documentées (pas de rename atomique fournisseur).
- **Sécurité/robustesse** : tests de fichiers tronqués/corrompus, longueurs incohérentes, blocs inconnus ; bornes avant allocation ; aucun panic.

### 4.5 Risques Phase 2 et mitigations

| Risque | Impact | Mitigation |
|---|---|---|
| PSD exporté non relu correctement par Photoshop à cause d'un détail de padding/ordre/drapeaux | Très élevé | Corpus de tests croisés, commencer par un PSD minimal (1 calque, 1 groupe, 1 masque) validé dans PhotoCraft/GIMP + psd-tools avant d'ajouter des fonctionnalités |
| Confusion utilisateur : croire que le PSD exporté est sans perte | Élevé | Libellé explicite « Copie de compatibilité Adobe (.psd) », rapport d'export listant les calques aplatis/proxys, rappel que `.pixelity` reste le maître ; ne pas appeler l'export PSD « Enregistrer » sans mention |
| Régression du renommage `.imgn` → `.pixelity` (WAL, récents, FFI, tests) | Moyen | Lecture rétrocompatible `.imgn`/anciens WAL/récents ; tests de migration ; version de schéma et MIME explicites ; bascule progressive avec feature flag si nécessaire |
| Perte silencieuse de fonctionnalités Pixelity dans l'export PSD | Moyen | Proxies raster + rapport d'avertissements ; aucun export sans retour d'information ; le maître `.pixelity` n'est jamais modifié |
| Taille du PSD exporté (proxies raster en plus des calques) | Faible/Moyen | Mesurer sur le benchmark 12 MP ; les proxies ne remplacent que les calques non raster ; documenter la limite |
| PSD non représentable à l'export (canvas > 30 000 px, profil exotique…) | Moyen | Valider les limites avant conversion ; erreur typée ou avertissement clair ; le `.pixelity` reste enregistrable |
| Régression WAL/récents/FFI | Moyen | Découpler format natif `.pixelity`, convertisseur PSD et instantané interne ; tests existants conservés ; incrément de version API et tests Dart/FFI |
| Profils couleur/profondeur | Moyen | Périmètre export PSD : RGB 8 bits ; règles explicites pour les 5 profils ; tests ΔE00 ; le `.pixelity` conserve le profil demandé |
| Documentation dérivée | Faible | Même PR/chantier : README, ARCHITECTURE, FEATURES, PARITY, ADR, specs |

---

## 5. Phase 3 — Convertisseur d'import `.psd` → `.pixelity` et conversions destructives autorisées

> **Prérequis** : Phase 1.5 terminée (jalon « Go convertisseur »). Les limites P2 (16/32 bits, modes couleur exotiques, smart objects, PSB) restent traitées par conversion destructive ou fallback composite, pas par une extension du domaine avant le convertisseur.

**Objectif** : « possibilité de lire n'importe quel fichier PSD Adobe », avec l'autorisation de convertir certaines opérations non destructives en opérations destructives pour compatibilité. Techniquement, le support Adobe d'import est un **convertisseur PSD/PSB → `.pixelity`** : il lit le PSD source, produit un document natif `.pixelity` (calques natifs, proxies raster, conversions autorisées) et affiche un rapport de compatibilité. En pratique : **tout PSD syntaxiquement valide et dans les limites de sécurité doit produire un résultat utile**, jamais un échec silencieux ni un fichier corrompu ; le PSD source n'est jamais modifié.

### 5.1 Pipeline d'import proposé

```text
octets PSD/PSB
  → 1. Détection et validation d'en-tête (8BPS, version 1/2, limites)
  → 2. Parseur format-level : ressources, blocs, layer records, canaux, composite
       (données brutes conservées pour blocs inconnus)
  → 3. Analyse de compatibilité : construction d'un PsdImportReport
       - features natives Pixelity
       - features approximables (mapping avec avertissement)
       - features nécessitant une conversion destructive (bake)
       - features ignorées
       - fallback composite disponible ou non
  → 4. Décision utilisateur / politique
       - natif/approx : ouvrir directement
       - destructif : demander autorisation (ou appliquer la politique choisie)
  → 5. Conversion vers le modèle natif Pixelity (`SessionArchive` → document `.pixelity`)
       (calques natifs + proxys raster + conversions autorisées)
  → 6. Ouverture de session sur le document `.pixelity` converti + affichage du rapport d'import
```

Le convertisseur expose deux directions symétriques et découplées du stockage natif :
- `psd_to_pixelity` (Phase 3) : octets/fichier PSD ou PSB → `SessionArchive` (document `.pixelity` en mémoire, enregistrable via le writer natif) + rapport d'import ;
- `pixelity_to_psd` (Phase 2) : `SessionArchive` (issu d'un `.pixelity`) → octets PSD + rapport d'export.

Le rapport d'import (`PsdImportReportDto` / type `pixelity-app` ou DTO FFI) doit contenir au minimum :
- nom du fichier, version PSD/PSB, dimensions, profondeur, mode couleur ;
- nombre de calques lus, nombre de groupes, statut de l'image fusionnée ;
- liste structurée d'éléments : `feature`, `layer_name`, `action` (`native`, `approximated`, `converted_destructive`, `ignored`, `unsupported`), `message`, `severity` ;
- résumé des conversions proposées/effectuées et si l'utilisateur a autorisé le mode destructif ;
- avertissement si l'ouverture s'est rabattue sur l'image fusionnée (perte de calques) ;
- rappel que le document produit est un `.pixelity` natif et que le PSD source est resté intact.

### 5.2 Matrice de fidélité d'import

| Élément PSD | Phase 3 — comportement cible | Conversion destructive autorisée ? | Notes |
|---|---|---|---|
| En-tête PSD v1 | Lecture native | — | PSB v2 : lecture dédiée avec longueurs 64 bits, limites mémoire |
| Profondeur 8 bits RGB/RGBA | **Natif** | — | RGB + alpha, canaux de calque |
| Niveaux de gris 8 bits | Natif si profil Pixelity `Niveaux de gris`, sinon conversion RGB | Oui (déclaration profil/conversion) | Pixelity stocke des tuiles RGBA8 |
| 16 / 32 bits (entier/flottant) | Conversion vers 8 bits | **Oui, avec avertissement** | Perte de précision ; arrondi documenté ; préférence : préserver la valeur si simple ? hors périmètre Pixelity |
| Indexed / Bitmap | Conversion vers RGB 8 bits (table de couleurs / seuil) | **Oui** | Bitmap 1 bit → niveaux 0/255 |
| Grayscale avec données Duotone | Traiter comme gris + conversion RGB | Oui | Données duotone non interprétées, avertir |
| CMYK / Lab | Conversion via profil ICC embarqué (`pixelity-color`, lcms2) vers sRGB/profil cible si possible ; sinon fallback composite | **Oui, avec avertissement** | Qualité dépend du profil ; sans profil, profil par défaut documenté ; ne pas utiliser de coefficients approximatifs silencieux |
| Multichannel / canaux spot | Fallback composite RGB ou conversion des canaux sélectionnés | Oui | Pas de modèle de canaux spot dans Pixelity |
| Calques raster, ordre, noms (`luni` + Pascal), visibilité, verrouillage | **Natif** | — | IDs `lyid` mappés vers IDs Pixelity stables |
| Groupes (`lsct`) | **Natif** vers `LayerKind::Group` + `depth` | — | Vérifier groupes ouverts/fermés, groupes vides, malformés |
| Opacité | Natif `0..255 → f32` | — | Quantification PSD |
| Modes de fusion 27 clés | Natif sauf `diss` | `diss` → Normal avec avertissement (ou opacité approchée) | Table §5.3 ; vérifier différences sémantiques groupes isolés/traversants |
| `Traversant` | Natif sur groupe | — | Sur calque non groupe : Normal + avertissement |
| Masques bitmap (`-2`/`-3`) | Natif vers masque bitmap ; densité/plume non nulles → approximation/avertissement | Optionnel : appliquer densité/plume ou ignorer avec avertissement | Masque `-3` + `-2` : conserver le masque utilisateur principal ; avertir si réel différent |
| Masques vectoriels (`vmsk`/`vsms`/`vscg`) | Mapping vers `VectorData` si convertible ; sinon conversion en masque bitmap ou rasterisation du calque | **Oui** | Densité/plume vectorielles non modélisées |
| Transformation/placement | Calque raster placé dans son rectangle PSD ; pas de transformation affine PSD native sauf smart object | Aplatir la géométrie dans les pixels si nécessaire | Pixelity applique transformation affine sur calque ; import PSD n'a souvent que rectangle + éventuel SoLd |
| Calques de réglage natifs | Mapping natif pour sous-ensemble validé (ex. `nvrt`, `levl`, `curv`, `expA`, `hue2`, `vibA`, `blnc`, `mixr`, `blwh`) ; sinon **proxy rasterisé/baké** | **Oui** | Attention : un calque de réglage PSD n'a pas de pixels propres ; pour le baker il faut évaluer son effet sur la pile sous-jacente, ou utiliser le composite fusionné. Prévoir rendu de référence PSD et tests d'oracle |
| Calques de remplissage (`SoCo`, `GdFl`, `PtFl`) | Remplissage uni/dégradé → calque raster (ou vecteur si simple) ; motif → raster avec avertissement | **Oui** | Motifs (`Patt`) non gérés comme ressource éditable |
| Effets de calque (`lfx2`, `lrFX`) | Contour/ombre portée/remplissage simple → `LayerStyle` si paramètres équivalents ; le reste → rendu/bake dans le proxy raster | **Oui** | Bevel, lueurs, satin, incrustation, ombre interne etc. non modélisés ; nécessite un moteur de rendu d'effets PSD ou le composite fusionné |
| Filtres dynamiques / smart objects (`SoLd`, `PlLd`, `lnk2`, `filterFX`) | Pas de modèle smart object : **aplatir en calque raster** (pixels du calque ou rendu du contenu embarqué) avec avertissement | **Oui** | Conserver les blocs bruts si le fichier n'est pas modifié ; ne pas promettre l'édition du smart object |
| Calques texte (`TySh` + `EngineData`) | Cas simple (1 style, police disponible, sans warp/paragraphe avancé) → `TextData` si polices compatibles ; sinon **rasterisation** (pixels de cache du calque ou rendu Pixelity) | **Oui** | Toujours avertir sur substitution/absence de police ; le rendu Photoshop vs cosmic-text peut différer ; tests d'oracle visuels |
| Formes/vecteurs (`vmsk`/`vsms`/`vscg` + SoCo/GdFl) | Mapping vers `VectorData` (formes/chemins, remplissage, contour) si convertible ; sinon rasterisation | **Oui** | Chemins PSD en coordonnées normalisées fixed-point, nœuds liés/non liés à mapper vers `PathNode` ; gradients/motifs/contours complexes à valider |
| Clipping masks (`clipping` = 1) | Conversion en groupe isolé/masque si possible, sinon aplatir les calques concernés | **Oui** | Pixelity n'a pas de clipping mask natif |
| Blend-if / plages de fusion, knockout | Non modélisés → ignorer avec avertissement, ou aplatir le groupe affecté | **Oui** (aplatir) | Peut changer l'apparence → privilégier fallback composite si critique |
| Opacité de remplissage distincte de l'opacité | Approximation (utiliser opacité) + avertissement, ou aplatir | **Oui** | Pas de champ fill opacity dans `Layer` |
| Guides, grilles, plans de travail, paths nommés, layer comps, canaux alpha nommés | Ignorés/avertissement ; guides pourraient être importés plus tard | Non nécessaire | Blocs bruts conservés en option dans le `.pixelity` pour un ré-export PSD non modifié |
| Sélection active / historique / plugins / 3D / vidéo / données inconnues | Ignorés avec avertissement | — | Ne jamais paniquer ; blocs bruts conservés en option dans le `.pixelity` converti |
| Image fusionnée absente | Reconstruire depuis les calques si possible ; sinon erreur `psd_missing_composite`/import partiel averti | — | PSD sans « Maximize Compatibility » |

### 5.3 Table de correspondance des modes de fusion

| Pixelity | PSD key | Statut |
|---|---|---|
| Normal | `norm` | natif |
| Obscurcir (Darken) | `dark` | natif |
| Produit (Multiply) | `mul ` | natif |
| Densité couleur - (Color Burn) | `idiv` | natif |
| Densité linéaire - (Linear Burn) | `lbrn` | natif |
| Couleur plus sombre (Darker Color) | `dkCl` | natif |
| Éclaircir (Lighten) | `lite` | natif |
| Superposition (Screen) | `scrn` | natif |
| Densité couleur + (Color Dodge) | `div ` | natif |
| Densité linéaire + (Linear Dodge) | `lddg` | natif |
| Couleur plus claire (Lighter Color) | `lgCl` | natif |
| Incrustation (Overlay) | `over` | natif |
| Lumière douce (Soft Light) | `sLit` | natif |
| Lumière crue (Hard Light) | `hLit` | natif |
| Lumière vive (Vivid Light) | `vLit` | natif |
| Lumière linéaire (Linear Light) | `lLit` | natif |
| Lumière ponctuelle (Pin Light) | `pLit` | natif |
| Mélange maximal (Hard Mix) | `hMix` | natif |
| Différence | `diff` | natif |
| Exclusion | `smud` | natif |
| Soustraction | `fsub` | natif |
| Division | `fdiv` | natif |
| Teinte | `hue ` | natif |
| Saturation | `sat ` | natif |
| Couleur | `colr` | natif |
| Luminosité | `lum ` | natif |
| Traversant (Pass Through) | `pass` | natif pour groupes uniquement |
| — | `diss` (Dissolve) | non supporté : conversion avertie en Normal/opacité |

Les modes sont réputés compatibles W3C/PDF, mais des différences numériques/arrondis avec Photoshop sont possibles (espaces de fusion, groupes isolés/traversants, alpha) : les tests d'oracle composite doivent quantifier les tolérances.

### 5.4 Politique de conversion destructive (autorisation utilisateur)

Trois niveaux de politique, sélectionnables dans l'UI/les réglages et **jamais silencieux** :

| Politique | Comportement | Usage |
|---|---|---|
| **Stricte** (par défaut ? à arbitrer) | Ouvre uniquement ce qui est représentable sans conversion destructive ; liste les blocages | Utilisateurs qui veulent zéro perte d'édition |
| **Compatibilité visuelle** (recommandée par défaut) | Convertit automatiquement les opérations non destructives sans équivalent en **calques raster/proxies** après **confirmation explicite** (dialogue listant les conversions), jamais d'écrasement du fichier source | Cas général : lire un PSD Photoshop et continuer à travailler |
| **Automatique / toujours autoriser** | Applique les mêmes conversions sans dialogue (préférence avancée), rapport toujours visible après coup | Lots, automatisation, utilisateurs avertis |

**Règles impératives** :
1. **Ne jamais modifier le fichier source** : toute conversion s'applique au document `.pixelity` produit par le convertisseur ; l'utilisateur enregistre ensuite ce `.pixelity` (format natif par défaut) ou en exporte une copie `.psd` sous un autre nom. Le PSD source reste intact.
2. **Hiérarchie de fidélité** : privilégier (a) représentation native Pixelity → (b) approximation native avec avertissement → (c) proxy raster du calque → (d) aplatissement du groupe/calque affecté → (e) **fallback image fusionnée** en dernier recours (si aucun autre moyen fiable), avec avertissement explicite « calques perdus, image fusionnée utilisée ».
3. **Traçabilité** : chaque conversion destructive crée des noms de calques explicites (ex. `[Converti] Ombre portée`, `[Rasterisé] Texte …`) et une entrée de rapport ; l'historique Pixelity démarre avec une entrée « Ouverture PSD — conversions appliquées » (ou conserve un aperçu des conversions dans l'historique si possible).
4. **Réversibilité autant que possible** : comme le résultat est un `.pixelity` natif, les données originales non représentables (texte/vecteur/réglages d'origine, blocs bruts, rapport) peuvent être conservées dans le `.pixelity` tant qu'aucune modification ne les invalide ; toute modification du calque converti invalide cette conservation. La ré-exportation `.psd` ne réécrit pas silencieusement des données devenues fausses.
5. **Sécurité et stabilité** : un PSD corrompu/au-delà des limites retourne une erreur typée et ne remplace pas le document courant (conversion atomique comme `openDocumentBytes` aujourd'hui : ne pas muter la session en cas d'échec).
6. **Blocs inconnus** : en import, les blocs inconnus peuvent être conservés dans le `.pixelity` (sous forme de blocs bruts/métadonnées optionnels) pour un ré-export PSD non modifié ; en cas de conversion destructive, prévenir que leur sémantique peut devenir incohérente et ne pas les réinjecter automatiquement dans un PSD modifié. Cette conservation est une option de fidélité du convertisseur, pas une exigence du format natif `.pixelity`.

### 5.5 Travaux techniques Phase 3

- **Parseur/écriture PSD complet** : en-tête, ressources, layer records, canaux, compression Raw/RLE/ZIP sans prédiction/ZIP avec prédiction (prédicteur horizontal 8 bits à implémenter), blocs additionnels, descripteurs (`ActionDescriptor`/OSType), `EngineData` texte.
- **PSB** : lecture avec longueurs 64 bits et limites mémoire ; écriture PSB optionnelle plus tard.
- **Moteur de conversion** (dans `pixelity-io::psd` + `pixelity-app` si commandes) :
  - rendu/bake des réglages et effets PSD non natifs ;
  - rendu des formes/remplissages/masques vectoriels vers raster ;
  - gestion des polices pour texte (polices embarquées Pixelity ou substitution) ;
  - conversions colorimétriques via `pixelity-color` (lcms2 déjà utilisé) : CMYK/Lab/profils inconnus → sRGB ou profil cible ;
  - aplatissement hiérarchique avec ordre et groupes.
- **Intégration FFI/UI** :
  - nouveaux DTO : `PsdImportOptionsDto` (politique de conversion, mode), `PsdImportReportDto` (features, warnings, conversions), `PsdExportOptionsDto` / `PsdExportResultDto` pour la direction inverse ;
  - retour d'ouverture enrichi ou méthode `lastImportReport()` / événement ; dialogue de confirmation des conversions destructives avant de produire le `.pixelity` ; panneau/liste des avertissements ;
  - l'ouverture d'un PSD crée un document `.pixelity` convertible dans la session : « Enregistrer » écrit ensuite `.pixelity` par défaut ; « Exporter en PSD » reste explicite ;
  - messages l10n FR/EN ;
  - gestion des erreurs typées dans `documents_screen.dart` et `FfiSession`.
- **Sécurité/limites** (alignées sur l'existant) :
  - dimensions max 30 000 (PSD) / 300 000 (PSB) mais **plafonnées par la politique Pixelity** (ex. 32 768 px et 100 Mpx par défaut, paramétrable avec garde-fous) ;
  - nombre max de calques (ex. 4 096), profondeur de groupes max (ex. 64), taille max de fichier/ressources/blocs (ex. 512 Mio décompressés, aligné sur `MAX_ARCHIVE_UNCOMPRESSED_BYTES`), poids max par calque/masque ;
  - vérification de toutes les multiplications `width * height * channels * bytes` avec dépassement contrôlé ;
  - lecture paresseuse des canaux (ne décoder les pixels que pour les calques retenus), libération progressive, limiter les budgets cumulés ;
  - fuzzing `cargo-fuzz` du parseur PSD (en développement hors build Android) ou tests de mutation ; aucun `unsafe` dans `pixelity-io` ;
  - refus des longueurs/rectangles hors bornes, canaux dupliqués, groupes malformés, cycles de smart objects, chemins à profondeur excessive.
- **Tests** :
  - parseur : tests unitaires par section, compression/prédiction, descripteurs, EngineData ;
  - corpus : PSD Photoshop réels (oracles), PSD synthétiques, fichiers corrompus/tronqués/fuzzés ;
  - **oracle composite** : comparaison du rendu Pixelity (ou de l'image importée convertie) avec l'image fusionnée du PSD, seuils ΔE00/PSNR à définir par type de contenu ;
  - tests de conversion destructive : vérifier que chaque conversion produit un calque proxy visible, un rapport cohérent et un comportement identique en réouverture ;
  - tests UI Flutter : dialogue d'autorisation, annulation, politique stricte vs compatibilité, affichage des avertissements ; `MockSession` aligné ;
  - tests FFI/Dart : ouverture PSD réaliste, rapport structuré, erreurs typées, atomicité de l'état.
- **Validation croisée** : ouvrir les PSD importés/réexportés dans PhotoCraft/GIMP/Krita et comparer visuellement/avec `psd-tools` ; documenter les écarts connus (texte, modes de fusion, effets).

### 5.6 Critères d'acceptation Phase 3

- [ ] Un panel représentatif de PSD Adobe réels (Photoshop 2026, anciens, PSD/PSB, 8/16 bits, RGB/CMYK, avec texte, groupes, masques, ajustements, styles, smart objects) se convertit en `.pixelity` **sans crash** et avec un rapport d'import complet.
- [ ] Un PSD avec « Maximize Compatibility » produit une image correcte même si Pixelity ne sait pas tout modéliser (fallback composite ou proxies) ; l'utilisateur voit clairement ce qui a été converti/perdu, et le résultat est un document `.pixelity` natif enregistrable par défaut.
- [ ] Aucune conversion destructive n'a lieu sans autorisation (politique par défaut) ni sans trace dans le rapport ; le fichier PSD source n'est jamais modifié ; « Enregistrer » après import écrit un `.pixelity`, pas le PSD source.
- [ ] Les limites de sécurité sont testées par fuzzing/corpus malveillant ; toute anomalie renvoie une erreur typée stable.
- [ ] Les budgets de performance d'ouverture/conversion sont mesurés sur hôte et Android réel, avec budgets publiés dans `docs/benchmarks/` (ex. conversion PSD 12 MP ≤ 1,5 s sur hôte, à affiner selon complexité).

---

## 6. Architecture cible et fichiers à créer / modifier

### 6.1 Modules et responsabilités

```text
core/pixelity-io/src/
  imgn.rs             # conteneur natif historique `.imgn` ; à faire évoluer/renommer vers `.pixelity`
                      # (ou exposer pixelity.rs qui réutilise le même conteneur ZIP/manifeste)
  pixelity.rs         # API native : write_pixelity, read_pixelity, write_pixelity_file,
                      # read_pixelity_file ; alias de lecture `.imgn` ; MIME/extension/schéma
  psd/
    mod.rs            # API publique du convertisseur : psd_to_pixelity, pixelity_to_psd,
                      # read_psd/write_psd bas niveau, PsdDocument, options, erreurs
    header.rs         # en-tête PSD/PSB, validation, limites
    resources.rs      # blocs de ressources 8BIM (ICC 1039, DPI 1005, vignette 1036…)
    layers.rs         # layer records, canaux, masques, groupes lsct, ordre
    tagged.rs         # Additional Layer Information : clés luni, lyid, lfx2, TySh, vmsk…
    descriptor.rs     # ActionDescriptor / OSType (si requis par lfx2/TySh/SoLd…)
    engine_data.rs    # EngineData texte (si texte natif en lecture/écriture)
    compression.rs    # Raw, RLE/PackBits, ZIP, prédiction horizontale
    image_data.rs     # composite fusionné
    raw_blocks.rs     # conservation optionnelle des blocs inconnus (round-trip PSD non modifié)
    mapping.rs        # SessionArchive ↔ PsdDocument (psd_to_pixelity / pixelity_to_psd, proxys)
    report.rs         # rapports d'import/export, avertissements, conversions
  lib.rs              # exports, détection signature ZIP/8BPS/8BPB
core/pixelity-core/src/              # Phase 1.5 (préalable au convertisseur)
  document.rs         # ICC brut, type couleur/profondeur déclarés (P0-1)
  adjustments.rs / adjustment_descriptors.rs # réglages compatibles PSD (P0-2)
  layer.rs / tree.rs / render.rs / styles.rs / vector.rs / text.rs
                      # clipping, fill opacity, paramètres de masque, LayerKind::Fill,
                      # masque vectoriel, styles étendus/texte riche (P0-3/P0-4/P1)
core/pixelity-app/src/
  archive.rs          # éventuels champs/métadonnées nécessaires, sans sérialisation
  session.rs/command.rs # si commande d'ouverture PSD enrichie ou rapport de session
core/pixelity-ffi/src/api/
  engine.rs           # save `.pixelity`, export_psd_document, open_document_bytes enrichi
  dto.rs              # DTO save/import/export/report
  import.rs           # adaptation éventuelle du flux d'import (conversion PSD → `.pixelity`)
  mod.rs              # API_VERSION 0.8.0
ui/lib/
  domain/session.dart, data/ffi_session.dart, test/support/mock_session.dart
  features/editor/editor_screen.dart, export_sheet.dart
  features/documents/documents_screen.dart
  domain/catalog.dart, core/l10n.dart
  src/rust/**         # bindings FRB régénérés
ui/android/app/src/main/kotlin/fr/dynatech/pixelity/MainActivity.kt
core/pixelity-app/tests/architecture.rs   # liste blanche de dépendances si crate PSD vendorisé
core/deny.toml                               # à modifier seulement si source/notice ajoutée (pas de git)
core/pixelity-io/tests/pixelity.rs           # round-trip `.pixelity`, lecture legacy `.imgn`
core/pixelity-io/tests/psd.rs               # convertisseur PSD ↔ `.pixelity`
core/pixelity-io/examples/io_bench.rs        # scénarios `.pixelity` et conversion PSD
docs/adr/0036-format-natif-pixelity-et-convertisseur-psd.md
docs/adr/0037-convertisseur-import-psd-et-politique-conversion.md
docs/ARCHITECTURE.md, docs/FEATURES.md, docs/PARITY.md, docs/M6.md, README.md
```

> **Règle d'architecture** : `pixelity-core` reste sans dépendance ; `pixelity-io` peut dépendre de `pixelity-app`/`pixelity-core` ; le parseur PSD ne doit pas dépendre de `pixelity-ffi`. Si un crate vendorisé est ajouté, l'ajouter à la liste blanche d'`architecture.rs` et vérifier `cargo deny check` (licences, sources Git interdites, avis).

### 6.2 Ordre des travaux et découpage en lots

| Lot | Phase | Contenu | Dépendances |
|---|---|---|---|
| **P1.1** | 1 | ADR, matrice de capacités, choix de politique, inventaire fichiers | — |
| **P1.2** | 1 | Corpus de test épinglé + harnais de comparaison/oracle + outils dev (psd-tools/PhotoCraft CLI) | — |
| **P1.3** | 1 | Spike B/C : lecture en-tête/ressources/calques/composite de 20 fixtures ; décision vendoriser vs propre | P1.2 |
| **P1.4** | 1 | Spécification `.pixelity` (renommage/version/MIME/legacy) + contrat des convertisseurs `pixelity_to_psd` / `psd_to_pixelity` + format de rapport | P1.1 |
| **PP.1** | 1.5 | **Préalable P0-1** : ICC brut dans `Document`/`SessionArchive`/`.pixelity`, profils arbitraires lcms2, profondeur/type couleur déclarés, tests ΔE00 | Phase 1 |
| **PP.2** | 1.5 | **Préalable P0-2** : réglages compatibles PSD (courbes à points, niveaux, exposition, Hue/Sat, Vibrance, Balance, Mixer, B&W, Invert), rendu + contrôles/UI | PP.1 |
| **PP.3** | 1.5 | **Préalable P0-3** : sémantique de calque PSD (clipping, opacité de remplissage, masque densité/plume/inversion/lien, verrouillages), archive additive + parité CPU/GPU | Phase 1 |
| **PP.4** | 1.5 | **Préalable P0-4** : `LayerKind::Fill` couleur/dégradé + masques vectoriels sur calque, rendu + UI | PP.3 |
| **PP.5** | 1.5 | **P1 livré** : styles de calque étendus, texte riche UI, vecteurs enrichis | PP.2–PP.4 |
| **PP.6** | 1.5 | **Jalon Go convertisseur validé** : goldens, parité CPU/GPU, aller-retour `.pixelity`/`.imgn`, ADR/matrice à jour, revue de sortie | PP.1–PP.4 + PP.5 |
| **P2.1** | 2 | Écriture PSD minimale (convertisseur d'export) : en-tête RGB 8 bits + 1 calque raster + composite + RLE ; validée psd-tools/PhotoCraft/GIMP | **PP.1–PP.4, PP.6 (jalon Phase 1.5)** |
| **P2.2** | 2 | Calques multiples, ordre, groupes `lsct`, noms Unicode (`luni`), `lyid`, opacité, modes de fusion, visibilité, verrouillage | P2.1 |
| **P2.3** | 2 | Masques bitmap (`-2`/`-3`), profils ICC/DPI, alpha/transparence, cas limites | P2.2 |
| **P2.4** | 2 | Format natif `.pixelity` : writer/reader, MIME, schéma, migration WAL/récents, lecture legacy `.imgn`, round-trip `SessionArchive` sans perte | P1.4 |
| **P2.5** | 2 | Projection des calques Texte/Vecteur/Réglage/Effets/Styles en proxies raster + rapport d'avertissements ; rendu composite garanti | P2.2, P2.4 |
| **P2.6** | 2 | FFI/UI/Android : sauvegarde `.pixelity` par défaut, API `export_psd_document`, détection `8BPS` à l'ouverture, libellés, MIME, propriétés, tests | P2.4, P2.5 |
| **P2.7** | 2 | Bascule « Enregistrer » sur `.pixelity` ; `.imgn` conservé en lecture/legacy ; export PSD explicitement « copie de compatibilité » ; docs/ADR | P2.1–P2.6 |
| **P3.1** | 3 | Parseur complet PSD/PSB (toutes compressions/prédiction, blocs, ressources, descripteurs) avec garde-fous + fuzzing | P1.3, **PP.1–PP.4, PP.6 (jalon Phase 1.5)** |
| **P3.2** | 3 | Rapport d'import + modèle de décision/politique + DTO FFI + UI dialogue/liste | P3.1 |
| **P3.3** | 3 | Convertisseur `psd_to_pixelity` : mapping natif PSD → `SessionArchive` (raster, groupes, masques, modes, réglages compatibles, remplissages simples, styles simples) | P3.1 |
| **P3.4** | 3 | Conversions destructives dans le `.pixelity` produit : proxy raster des calques non représentables, bake réglages/effets/texte/vecteurs, fallback composite, couleur/profondeur | P3.3 |
| **P3.5** | 3 | Corpus d'oracle composite, allers-retours `.pixelity` ↔ PSD, tests d'intégration FFI/UI/Android, benchmarks, documentation et limites | P3.2–P3.4 |

---

## 7. Risques globaux, sécurité et gouvernance

| Risque | Gravité | Mitigation |
|---|---|---|
| PSD est un format riche et partiellement documenté ; promesse « n'importe quel PSD » irréaliste sans fallback | Élevée | Hiérarchie native → approximé → proxy → composite ; rapport transparent ; jamais de panic ; tester sur corpus réel |
| Démarrer le convertisseur avant la consolidation du modèle Pixelity (Phase 1.5) | Élevée | Gate « Go convertisseur » après PP.1–PP.4/PP.6 ; aucun lot P2.x/P3.x avant ce jalon ; éviter une double refonte convertisseur + domaine |
| Bombes de décompression / allocations massives / fichiers hostiles | Élevée | Limites strictes, décodage paresseux, vérifications avant allocation, budgets cumulés, fuzzing, tests de corpus malveillant |
| Perte silencieuse de fonctionnalités Pixelity dans les conversions PSD | Élevée | `.pixelity` reste le maître natif sans perte ; export PSD = copie de compatibilité avec rapport d'avertissements ; import PSD = conversion vers `.pixelity` avec conversions autorisées/traçées |
| Conversions destructives non consenties | Élevée | Politique explicite, confirmation utilisateur, rapport détaillé, fichier source jamais modifié |
| Incompatibilité de licence/dépendance (notamment Git ou GPL) | Moyenne | `deny.toml` maintenu strict ; GIMP/Krita uniquement comme références ; notices MIT/Apache si code PhotoCraft réutilisé |
| Régression du renommage `.imgn` → `.pixelity` (sauvegarde, WAL, récents) | Moyenne | Lecture rétrocompatible `.imgn` et anciens WAL/récents ; tests de migration ; format natif identique sous-jacent ; migration progressive |
| Coût mémoire des gros fichiers via FFI (`Vec<u8>` complet) | Moyenne | Limites de taille explicites en Phase 2/3 ; étude d'un chemin fichier/streaming ou lecture paresseuse plus tard |
| Dérive documentaire (déjà présente pour SVG) | Faible | Mettre à jour README/ARCHITECTURE/FEATURES/PARITY/ADR dans chaque lot ; ce document devient la référence de planification |

---

## 8. Questions ouvertes à trancher (avec recommandation)

1. **Nom et schéma du format natif `.pixelity`** : même conteneur ZIP/manifeste 1.0 sous la nouvelle extension (recommandé) ou bump mineur `1.1` avec champ `native_format` ? → **Recommandation : même structure compatible, extension `.pixelity`, MIME `application/x-pixelity`, lecture de `.imgn` 1.0 conservée** ; aucun bloc privé dans PSD par défaut.
2. **Politique d'import par défaut** : `Compatibilité visuelle` avec confirmation (recommandé) ou `Stricte` avec choix explicite à chaque fois ? → Recommandation : **Compatibilité visuelle + dialogue de confirmation** ; préférence avancée pour automatiser.
3. **PSB** : lecture en Phase 3 dès le MVP ou après PSD v1 ? → **Lecture PSB en Phase 3.1/3.2** (les PSD Adobe réels peuvent dépasser 2 Go) ; écriture PSB différée.
4. **Profils couleur à l'export PSD** : écrire toujours RGB 8 bits avec profil ICC du catalogue (convertir/Niveaux de gris → RGB) et avertir ? → **Oui**, décision à confirmer par tests ΔE00 ; le `.pixelity` maître conserve le profil demandé.
5. **Récents/WAL** : basculer les instantanés internes vers `.pixelity` ? → **Oui, recommander `.pixelity` (cohérence avec le format natif) avec lecture des anciens `.imgn`** ; le PSD n'est jamais utilisé pour le stockage interne.
6. **`save_native_document`** : conserver le nom avec une sémantique `.pixelity` ou renommer ? → **Faire retourner `.pixelity` à `save_native_document()` (ou alias `save_pixelity_document()`) et ajouter une API distincte `export_psd_document()`** ; bump `API_VERSION` 0.8.0.
7. **Date de bascule du défaut** : `.pixelity` peut devenir le défaut dès le lot P2.4/P2.6 ; l'export PSD est disponible quand le convertisseur est prêt et reste une action explicite, pas le format d'enregistrement par défaut.
8. **Périmètre à atteindre avant le convertisseur** : P0 seul (ICC, réglages PSD, sémantique de calques, remplissages/masques vectoriels) ou P0 + P1 (styles étendus, texte riche) ? → Recommandation : **P0 obligatoire (Phase 1.5) ; P1 conditionnel selon l'objectif d'édition PSD** (sinon conversion destructive explicitement autorisée en Phase 3).

---

## 9. Références

### Références externes

- Adobe, *Photoshop File Formats Specification* (nov. 2019) — <https://www.adobe.com/devnet-apps/photoshop/fileformatashtml/>
- PhotoCraft — <https://github.com/storytold/photocraft> (MIT OR Apache-2.0) ; architecture et section `craft-psd` : `docs/architecture.md` du dépôt ; corpus d'oracles Photoshop : <https://github.com/storytold/photocraft-corpus> ; dépendance `craft-psd` dans `storytold/craft-libs` (MIT/Apache-2.0, vérifier `LICENSE-MIT`/`LICENSE-APACHE` et notices).
- psd-tools — <https://github.com/psd-tools/psd-tools> (MIT), documentation <https://psd-tools.readthedocs.io/>.
- ag-psd — <https://github.com/Agamnentzar/ag-psd> (MIT ; limitations et avertissements de sécurité dans le README).
- GIMP — politique formats et export PSD : <https://developer.gimp.org/core/standards/images/>, <https://docs.gimp.org/3.2/en/file-psd-export.html> (GPLv3, référence comportementale).
- Krita — documentation PSD : <https://docs.krita.org/en/general_concepts/file_formats/file_psd.html> (GPLv3, référence comportementale).
- crate Rust `psd` — <https://crates.io/crates/psd> / <https://github.com/chinedufn/psd> (MIT OR Apache-2.0, 0.3.5, lecture seule).

### Références internes Pixelity

- `docs/adr/0025-codecs-images-metadonnees-heic.md`
- `docs/adr/0026-format-imgn-zip-versionne.md`
- `docs/adr/0027-autosave-wal-et-reprise.md`
- `docs/ARCHITECTURE.md` (§3 domaine, §4 ports, §6 contrat FFI, §8 persistance, §9 Flutter)
- `docs/M6.md`, `docs/FEATURES.md` (`DOC-03`, `DOC-12`, `DOC-13`), `docs/PARITY.md`
- `core/pixelity-app/src/archive.rs`, `core/pixelity-core/src/{document,layer,styles,text,vector,effects,adjustments,blend}.rs`
- `core/pixelity-io/src/{lib,codec,imgn,wal,recents,svg,svg_export}.rs`
- `core/pixelity-ffi/src/api/{mod,engine,import,dto,mapping}.rs`
- `ui/lib/features/editor/{editor_screen,export_sheet}.dart`, `ui/lib/features/documents/documents_screen.dart`, `ui/lib/domain/{catalog,session}.dart`, `ui/lib/data/{ffi_session,platform_io}.dart`, `ui/lib/core/l10n.dart`
- `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/MainActivity.kt`
- `core/pixelity-app/tests/architecture.rs`, `core/deny.toml`, `tools/check.sh`

---

## 10. Checklist d'exécution synthétique

```text
Phase 1 — Analyse
[ ] Rédiger ADR-0036 (format natif .pixelity + convertisseur PSD) et ADR-0037 (convertisseur d'import/conversions)
[ ] Figer la matrice de capacités Pixelity ↔ PSD et le contrat psd_to_pixelity / pixelity_to_psd
[ ] Épingler corpus PhotoCraft/psd-tools/ag-psd + harnais oracle composite
[ ] Spike craft-psd vendorisé vs parseur propre ; décision et estimation
[ ] Prototyper lecture en-tête/ressources/calques/composite sur fixtures

Phase 1.5 — Phase préalable au convertisseur (avant P2.x/P3.x)
[x] PP.1 — ICC brut + fidélité couleur/profondeur dans Document/SessionArchive/.pixelity + lcms2 + tests ΔE00
      ✅ ICC brut persistant, import ICC arbitraire → sRGB, export PNG/JPEG/WebP/TIFF avec ICC embarqué + export ICC cible arbitraire, corpus ΔE00 élargi
[x] PP.2 — Réglages compatibles PSD (courbes à points, niveaux, exposition, Hue/Sat, Vibrance, Balance, Mixer, B&W, Invert)
      ✅ contrôles structurés + rendu CPU/GPU + UI `PsdAdjustmentEditors` + goldens `pp2_psd_*` + presse-papiers `psd.*` + tests ; confort restant : glisser-déposer des points
[x] PP.3 — Sémantique calque PSD (clipping, opacité de remplissage, paramètres de masque, verrouillages) + CPU/GPU
      ✅ modèle/archive/DTO, fill opacity séparée des styles/effets, masque, verrouillages, clipping CPU+GPU, commandes et UI menu de calque
[x] PP.4 — Calques de remplissage (couleur/dégradé) + masques vectoriels sur calque
      ✅ modèle/archive/DTO/Dart + rendu CPU/GPU + SVG (masques inclus) + éditeur UI avancé + masque vectoriel générique CPU/GPU + tests ; hors minimum : édition de nœuds d'un tracé personnalisé, motif raster
[x] PP.5 — P1 styles de calque étendus, texte riche UI, vecteurs enrichis
[x] PP.6 — Goldens, parité CPU/GPU, aller-retour .pixelity/.imgn, ADR/matrice à jour
[x] Jalon « Go convertisseur » validé (prérequis terminés ; convertisseur PSD non encore implémenté)

Phase 2 — Format natif .pixelity + convertisseur d'export PSD
[x] Implémenter/renommer le format natif .pixelity (writer/reader, MIME, schéma, legacy .imgn)
[x] Migrer WAL/récents vers .pixelity avec lecture des anciens .imgn/.imgn.wal
[x] Ajouter le convertisseur factice .imgn → .pixelity (composant LegacyImgnToPixelityConverter)
[x] Écrire le convertisseur .pixelity → .psd minimal RGB 8 bits + RLE + composite (P2.1 ; validé structure + composite + calques par psd-tools ; PhotoCraft/GIMP à refaire si disponibles)
[x] Ajouter calques multiples, ordre, groupes lsct, luni/lyid, modes, opacité, flags (P2.2 partiel : calques multiples, ordre, groupes `lsct`, `luni`, modes, opacité, visibilité, écrêtage, verrouillage transparence ; `lyid`/ressource calque actif restent à ajouter)
[x] Ajouter masques bitmap, ICC/DPI, alpha, limites (P2.3 : masques `-2`, ICC 1039, résolution 1005, limites, composite 4 canaux RGBA avec compte de calques négatif quand la transparence est présente, validé `psd-tools` RGBA ; cas limites extrêmes restant à couvrir au fil des tests)
[x] Projeter texte/vecteur/réglages/effets/styles en proxies raster + rapport d'avertissements (P2.5 : proxies render pleine résolution pour texte/vecteur/remplissage et raster avec styles/effets/transformation/masque paramétré, groupes `lsct` conservés, calques de réglage aplatis avec les calques inférieurs du groupe en `[Converti] …` avec remplacement des calques remplacés, rapport `ExportFileDto.warnings` affiché UI ; limite : styles/effets portés par un groupe signalés mais non proxyfiés)
[x] FFI/UI/Android : Enregistrer (.pixelity) par défaut, MIME, l10n, tests ; export PSD branché sur la feuille d'export, détection `8BPS`/`.psd` à l'ouverture, MIME Android (P2.6 partiel : API dédiée `export_psd_document` + rapport d'avertissements restent à ajouter)
[x] Basculer Enregistrer sur .pixelity ; garder .imgn lisible/legacy (conversion factice à l'ouverture) ; docs

Phase 3 — Convertisseur d'import PSD → .pixelity + conversions destructives
[~] Parseur complet PSD/PSB (P3.1 partiel : PSD v1 8/16 bits RVB, niveaux de gris, indexé, CMJN, Raw/RLE/ZIP/prédiction, ressources ICC/DPI, calques, groupes `lsct`, masques `-2`, noms `luni` ; PSB, 32 bits, Lab/Multichannel/Duotone, descripteurs `ActionDescriptor`/EngineData et blocs avancés renvoient une erreur typée)
[x] Garde-fous mémoire/limites + tests de troncature/corruption (P3.1 ; fuzzing/corpus hostile complet restant)
[x] Rapport d'import + politique Stricte/Compatibilité/Auto + dialogue UI (P3.2 : `PsdImportReport`/`PsdImportIssue` + `inspect_psd`/`import_psd`, détection `TySh`/`vmsk`/`SoCo`/`GdFl`/`lfx2`/réglages/smart objects/Dissolve, DTO FFI `PsdImportReportDto`/Dart `PsdImportReport`, confirmation destructive et rapport dans l'accueil)
[~] Mapping natif psd_to_pixelity (P3.3 partiel : raster, groupes, masques, opacité/modes/visibilité/écrêtage/verrouillage transparence ; réglages/styles/texte/vecteur natifs et `lyid` restant à faire)
[~] Conversions destructives vers .pixelity (P3.4 partiel : 16 bits → 8 bits par troncature, niveaux de gris/indexé/CMJN → RVB8 avec avertissements, fallback image fusionnée si calques sans pixels exploitables ou si un calque texte/vecteur/réglage/effets visible n'a aucun pixel, remplissage couleur unie `SoCo` et dégradés `GdFl` linéaire/radial mappés en `LayerKind::Fill` natif, **réglages `nvrt` Inversion, `levl` Niveaux, `blnc` Balance couleur, `hue2` Teinte/Saturation, `curv` Courbes, `vibA` Vibrance, `blwh` Noir & blanc, `mixr` Mélangeur de canaux, `expA` Exposition, `post` Postérisation et `thrs` Seuil mappés en calques `Adjustment` natifs avec contrôles `psd.*`/natifs et rendu vérifié** ; modes avancés `GdFl`, motifs `PtFl`, bake natif effets/texte/vecteur et profils ICC CMJN restant à faire)
[x] Fallback image fusionnée quand le PSD n'a aucun calque ou aucun calque avec pixels exploitables, averti dans le rapport + fichier source jamais modifié
[~] Corpus d'oracle composite, allers-retours .pixelity ↔ PSD, tests FFI/UI/Android, benchmarks, documentation (P3.5 partiel : tests Rust/FFI/UI, fixture de référence psd-tools groupe+masque, mutations/fuzzing déterministe sans panique avec erreurs typées, benchmark hôte PSD 12 MP `write_psd` 67,79 ms / `read_psd` 83,89 ms / 26,59 Mo dans `docs/benchmarks/PSD.md` ; corpus Photoshop/GIMP/Krita, oracle composite ΔE00/SSIM et `cargo-fuzz` continu restant à faire)
```
