# AIM-01 / AIM-02 / AIM-03 / AIM-05 — Actions automatiques classiques : super-résolution, détourage, amélioration, recadrage/redressement

- Statut : spécifié — intégré session/FFI/Dart/UI (AIM-01/02/03/05) ; limites classiques/qualité/Android restantes (audit 2026-12-16, base bc51d9a)
- Domaine : IA et automatisation (algorithmes classiques)
- Cible : V1 (AIM-02, AIM-03, AIM-05) / V2 (AIM-01)
- Jalon : M8 (M11 : modèles locaux optionnels derrière port)

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:super-resolution — https://support.apple.com/guide/pixelmator-pro/pix1d6f0eac3/mac | 2026-12-15 | Guide v5.0 : agrandissement par facteur (1,5× à 4×), réduction de bruit, amélioration des visages et choix de moteur (reformulé). |
| SRC-02 | G:remove-background — https://support.apple.com/guide/pixelmator-pro/pix9c48d501c/mac | 2026-12-15 | Guide v5.0 : suppression automatique de l'arrière-plan d'un calque, produisant un masque modifiable par la suite (reformulé). |
| SRC-03 | G:auto-enhance — https://support.apple.com/guide/pixelmator-pro/pix72e5d7b09/mac | 2026-12-15 | Guide v5.0 : amélioration automatique de la couleur/luminosité de l'image (reformulé). |
| SRC-04 | G:auto-crop — https://support.apple.com/guide/pixelmator-pro/pixc21dd3a40/mac | 2026-12-15 | Guide v5.0 : recadrage et redressement automatiques, notamment détection d'horizon/inclinaison (reformulé). |
| SRC-05 | G:crop-straighten — https://support.apple.com/guide/pixelmator-pro/pixb0ea7e75d/mac | 2026-12-15 | Guide v5.0 : recadrage non destructif et redressement par rotation/réglage d'angle (reformulé). |
| SRC-06 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-15 | Réglage `superResolution` : `factor` choix `×1,5`/`×2`/`×3`/`×4`, `denoise` bascule (défaut 1), `face` bascule (défaut 1), `engine` choix `Local (recommandé)`/`Serveur`. Outil `crop` : `ratio`, `straighten` −45..45° (pas 0,1°), `cropOverlay`, `deleteOutside`, `resetCrop`. |
| SRC-07 | `docs/FEATURES.md` §11 (AIM-01, AIM-02, AIM-03, AIM-05), `docs/PLAN.md` §5 (M8, M11), `docs/ARCHITECTURE.md` §2, §3.1, §7.3 | 2026-12-15 | M8 : super-résolution, détourage, amélioration et recadrage/redressement automatiques par algorithmes **classiques déterministes sans modèle IA** ; M11 : modèles locaux ONNX optionnels derrière le port `pixelity-ml`, repli intégral sur les algorithmes classiques M8. |
| SRC-08 | `core/pixelity-core/src/auto_retouch.rs`, `core/pixelity-core/src/adjustments.rs` (M5), ADR-0021, ADR-0033 | 2026-12-15 | Socle pur `pixelity-core::auto_retouch` (en cours) ; recadrage non destructif par spécification affine (ADR-0021) ; réglages M5 `whiteBalance`/`exposure`/`levels`/`curves`/`vibrance` disponibles pour appliquer l'amélioration auto sans écraser les pixels ; `superResolution` M5 était une identité documentée sans modèle ; ADR-0033 fixe la stratégie classique + port M11 optionnel. |
| SRC-09 | Concepts publics : interpolation de Lanczos, modèles de couleur de fond + segmentation par propagation/geodesic, balance des blancs gray-world, détection d'horizon par gradients/Hough, statistiques de percentiles | 2026-12-15 | Concepts classiques publics ; formules, seuils et architecture retenus définis par nous, aucune implémentation tierce ni modèle pré-entraîné copié. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Automatiser les opérations d'image courantes — agrandir une image, isoler un sujet, corriger
globalement une photo, redresser/recadrer un horizon — avec des résultats prévisibles et
déterministes, sans modèle IA obligatoire, tout en préparant un remplacement/assistance
optionnelle par modèles locaux en M11.

## Comportement attendu

- Entrées : document/calque actif, pixels RGBA8 sRGB décodés en linéaire prémultiplié,
  paramètres du catalogue ; pour AIM-02 le calque actif (ou le composite selon l'action) ; pour
  AIM-01 le document ou le calque raster cible ; pour AIM-05 la vue/cadrage courants.
- Sorties :
  - AIM-01 : nouvelle image/calque agrandi au facteur demandé (dimensions
    `round(w·f) × round(h·f)`), document redimensionné de façon réversible ou calque transformé
    selon l'action choisie ;
  - AIM-02 : masque de calque doux (`Mask`), éditable ensuite avec les outils de sélection/masque,
    aucune destruction des pixels sources ;
  - AIM-03 : amélioration appliquée comme réglages non destructifs existants (ou opérateur
    d'amélioration) avec une seule entrée d'historique « Amélioration automatique » ;
  - AIM-05 : spécification de recadrage/redressement (angle + rectangle) appliquée au canevas
    non destructif (ADR-0021), l'utilisateur pouvant confirmer/ajuster.
- Non destructif : oui pour AIM-02 (masque), AIM-03 (réglages), AIM-05 (affine de vue) ;
  AIM-01 crée une nouvelle taille/état réversible par snapshot COW (aucune perte de l'original
  avant validation).
- Interaction avec : historique (une entrée par action, paramètres inclus), annulation exacte,
  sélection/masques (AIM-02), pile de réglages/crop non destructif, export (AIM-01 applique
  l'agrandissement sur le document/calque cible), M11 optionnel (ces mêmes actions peuvent
  déléguer au port `pixelity-ml` si un modèle compatible est installé, avec repli classique
  transparent).

## Paramètres

### AIM-01 — Super-résolution classique

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| `factor` | choix | `×1,5`, `×2`, `×3`, `×4` | `×2` (premier choix utile) | Facteurs du catalogue ; dimensions calculées par `round`. |
| `denoise` | bascule | 0 / 1 | 1 | Applique un débruitage classique léger (RTC-08 `Rapide`, luminance/chroma modérés) avant agrandissement. |
| `face` | bascule | 0 / 1 | 1 | Conservé pour compatibilité M11 ; **sans effet en M8** (pas de détecteur de visages, documenté). |
| `engine` | choix | `Local`, `Serveur` | `Local` | M8 : `Serveur` est indisponible/refusé avec message clair (aucun appel réseau) ; `Local` = classique M8. |

### AIM-02 — Suppression de fond automatique

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| `tolerance` (interne, réglable après coup si exposé) | flottant | 0,02..0,4 | 0,10 | Seuil de distance au modèle de fond (OKLab normalisé). |
| `edgeRefine` (interne) | bascule | 0 / 1 | 1 | Raffinement des bords par filtre guidé/bilatéral. |
| `feather` (interne) | flottant | 0..4 px | 1 | Adoucissement du masque. |
| `sampleAll` (interne) | bascule | 0 / 1 | 0 | 1 = analyser le composite visible ; 0 = calque actif seul. |

### AIM-03 — Amélioration automatique

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| `strength` | flottant | 0..1 | 0,7 | Amplitude globale des corrections proposées. |
| `preserveTone` | bascule | 0 / 1 | 1 | Limite l'écrêtage des hautes lumières/ombres. |

### AIM-05 — Recadrage et redressement automatiques

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| `angle` | flottant | −45..45° | 0 | Angle détecté, borné à la plage du catalogue `crop.straighten`. |
| `autoCrop` | bascule | 0 / 1 | 1 | Rogner les bords uniformes et appliquer le plus grand rectangle inscrit après redressement. |
| `ratio` | choix | `Libre`, `Original`, `1:1`, `4:3`, `3:2`, `16:9`, `9:16` | `Libre` | Contrainte de proportions optionnelle du catalogue. |
| `confidence` | interne | 0..1 | — | Score de confiance de l'horizon ; sous 0,35 l'angle est ramené à 0° (aucun redressement hasardeux). |

## Algorithme de référence

Défini par nous, déterministe, sans IA ni modèle en M8 ; calculs en linéaire prémultiplié `f32`
(sauf mentions en sRGB encodé), alpha préservé, bornage `[0,1]` et écriture RGBA8 déterministe.
Aucune horloge, aucun RNG global, aucun réseau. Les algorithmes sont regroupés dans
`pixelity-core::auto_retouch` (pur) avec éventuels helpers de rendu CPU par tuiles.

### AIM-01 — Super-résolution classique

1. **Validation.** Vérifier `factor ∈ {1,5, 2, 3, 4}`, dimensions source > 0, taille de sortie
   `W' = round(w·f)`, `H' = round(h·f)` ; refuser si `W'·H' > 100 000 000` (garde-fou mémoire,
   erreur typée sans mutation) ou si l'entrée est vide. `engine = Serveur` refusé en M8.
2. **Débruitage optionnel.** Si `denoise = 1`, appliquer RTC-08 `Rapide` avec
   `luminance = 0,15`, `chroma = 0,20`, `detail = 0,7` sur l'image source (déterministe,
   alpha inchangé). `face` ignoré (no-op documenté).
3. **Agrandissement.** Rééchantillonner en prémultiplié linéaire par **Lanczos-3 séparable**
   (noyau `sinc(x)·sinc(x/3)` pour `|x| < 3`, normalisé par somme des poids) : pour chaque
   pixel de sortie `(X,Y)`, coordonnée source `x = (X + 0,5)/f − 0,5`, `y` idem ; appliquer le
   noyau horizontal puis vertical (ou 2D produit), bords clamp ; poids précalculés par ligne
   et colonne (mêmes poids pour tous les pixels → rapide et déterministe). Les valeurs
   négatives éventuelles sont bornées à `[0,1]` après reconstruction, alpha inclus (prémultiplié).
   Le résultat est écrit par tuiles de sortie avec halo source de 3 px (empreinte Lanczos) pour
   permettre le rendu par tuiles sans couture.
4. **Renforcement léger (fixé par nous).** Après agrandissement, appliquer un léger masque flou
   sur la luminance (`amount = 0,25`, `σ = 0,6 px`, clamp des halos 3×3) pour compenser la
   douceur du rééchantillonnage ; aucun ajout de détail inventé (pas de super-résolution
   générative). Sortie finale bornée, alpha rééchantillonné en prémultiplié.
5. **Non-destructif et historique.** Créer un nouvel état/document agrandi ou remplacer le
   contenu du calque cible selon la commande, avec snapshot COW avant ; une entrée d'historique
   « Super résolution ×f — <nom> » ; undo restaure exactement dimensions et pixels d'origine.
   Performance : bornée par la taille de sortie, mesurée sur 12 MP (facteur ×2) ≤ 2 s sur
   appareil cible ; garde-fou mémoire.

### AIM-02 — Suppression de fond automatique (masque éditable)

1. **Préparation.** Extraire le tampon d'analyse (calque actif ou composite selon `sampleAll`)
   en linéaire prémultiplié, dé-prémultiplié en couleur droite ; les pixels transparents sont
   considérés comme fond. Réduire éventuellement à une résolution d'analyse max 1024 px de côté
   (moyenne de blocs) pour les statistiques, puis raffiner le masque à pleine résolution.
2. **Modèle de fond par bordure.** Échantillonner une bande de bordure de largeur
   `b = max(4 px, round(0,04·min(w,h)))` (hors pixels totalement transparents), convertir en
   OKLab (formules publiques Oklab, ou à défaut linéaire sRGB ; définies par nous : OKLab).
   Regrouper ces couleurs en `k = 4` classes par **k-means déterministe** : initialisation par
   quantiles de luminance triés (pas de tirage aléatoire), 8 itérations max, affectation au
   centroïde le plus proche avec tie-break par indice ; conserver les centres `C_j` et la
   dispersion moyenne `σ`. Le fond est supposé majoritairement présent sur la bordure
   (heuristique classique, définie par nous).
3. **Carte de probabilité de fond.** Pour chaque pixel d'analyse, calculer la distance OKLab
   minimale aux centres `d(p) = min_j ‖L(p) − C_j‖` et la probabilité de fond
   `P_bg(p) = 1 − smoothstep(tolerance·0,5, tolerance·1,5, d(p)/max(σ, ε))` (seuils bornés).
   Combiner avec une **propagation géodésique depuis les bords** : parcours en largeur/
   Dijkstra déterministe (file de priorité ordonnée par `(coût, y, x)` pour les égalités) où
   le coût d'un pas est `1 + λ·‖couleur(p) − couleur(q)‖` (λ = 4) ; un pixel est marqué fond
   si accessible depuis la bordure avec un coût moyen faible et `P_bg` élevée, ce qui évite
   d'effacer une zone de couleur proche du fond mais non connectée (sujet entouré). Fusion :
   `fond = accessible_et_P_bg` ; seuil adaptatif dérivé de la distribution (Otsu déterministe
   sur `P_bg` des pixels accessibles) borné à `[tolerance·0,5, tolerance·1,5]`.
4. **Nettoyage morphologique.** Sur le masque binaire, appliquer une ouverture puis fermeture
   3×3 (érosion/dilatation déterministes) pour retirer les poussières et trous isolés ; retirer
   les composantes de fond de surface < 0,1 % de l'image (parcours de composants connexes
   4-voisins avec ordre déterministe).
5. **Raffinement des bords.** Si `edgeRefine = 1`, calculer un masque doux par filtre guidé
   (ou bilatéral) guidé par l'image sur une bande de 2–3 px autour de la frontière, puis flou
   gaussien de `feather` px (1 px par défaut) ; le masque final `M ∈ [0,1]` est appliqué comme
   **masque de calque** (les pixels du calque ne sont pas effacés). Le masque est éditable
   ensuite (outils de masque/sélection), activable/désactivable, et l'action est annulable
   (une entrée d'historique « Suppression de fond — <nom> »).
6. **Performance.** Analyse sur ≤ 1024 px + raffinement par bandes de bord (pas de calcul plein
   12 MP inutile) ≤ 2 s sur appareil cible ; aucune dépendance ML en M8.

### AIM-03 — Amélioration automatique (couleur/lumière)

1. **Statistiques.** Sous-échantillonner de façon déterministe (pas fixe ou niveaux de
   pyramide jusqu'à ≤ 512 px de côté) ; ignorer les pixels d'alpha < 0,5. Calculer en linéaire
   prémultiplié :
   - percentiles de luminance `Y` à 0,5 %, 1 %, 50 %, 99 %, 99,5 % (tri des échantillons ou
     histogramme 1024 classes, déterministe) ;
   - moyennes RGB robustes (exclure les 1 % extrêmes par luminance) pour la balance des blancs.
2. **Balance des blancs.** Estimation gray-world robuste : `μ_R, μ_G, μ_B` ; gains
   `g_c = Y_moy / max(μ_c, ε)` normalisés pour préserver la luminance (`g_c / (0,2126·g_R +
   0,7152·g_G + 0,0722·g_B)`), bornés `[0,5, 2,0]`, mélangés par `strength·0,5` autour de
   l'identité ; conversion en `temperature`/`tint` du réglage `whiteBalance` M5 par recherche
   déterministe grossière (grille de 2000..11000 K par pas de 100 K, tint −30..30 par pas de 5 ;
   choisir le couple qui minimise l'écart aux gains cibles, tie-break lexicographique) ou
   appliquer directement un opérateur de gain linéaire non destructif (choix d'implémentation
   laissé à l'adaptateur ; le spec exige un **réglage non destructif** et des paramètres
   reproductibles).
3. **Exposition et tons.** Cible de médiane de luminance `0,18` (linéaire, bornée selon
   `preserveTone`) : `EV = clamp(log2(0,18 / max(Y_median, ε)), −2, +2) · strength`. Points
   noir/blanc : `BP = percentile(Y, 0,5 %)`, `WP = percentile(Y, 99,5 %)` ; si `WP − BP` est
   faible (< 0,05), laisser les niveaux neutres ; sinon calculer les entrées/sorties de
   `levels` pour recadrer doucement `[BP, WP]` vers `[0, 1]` avec `strength` (sans écrêter les
   extrêmes au-delà de 0,5 %). Ajouter une courbe en S légère (`contraste` équivalent) si
   l'écart interquartile est faible (image plate), bornée.
4. **Couleur.** Si la chroma moyenne OKLab est faible (< 0,08) ou si l'image est terne,
   proposer `vibrance = 0,25·strength` et `saturation = 0,10·strength` (réglage M5 `vibrance`,
   protection des tons de peau active) ; sinon ne rien ajouter. Aucune détection de visage ni ML.
5. **Application non destructive.** Créer/mettre à jour les instances de réglages M5
   (`whiteBalance`, `exposure`, `levels`/`curves`, `vibrance`) dans la pile ou un calque de
   réglage dédié, avec une **seule** entrée d'historique « Amélioration automatique — <nom> »
   contenant les paramètres calculés ; l'utilisateur peut ajuster/annuler chaque réglage.
   Déterminisme : mêmes pixels d'entrée → mêmes paramètres et même rendu. Performance :
   statistiques ≤ 100 ms sur 12 MP (échantillonnage), application ≤ 300 ms (budget M5).
6. **M11.** Un modèle optionnel pourra proposer des paramètres (ou une correction locale) via
   le port `pixelity-ml` ; en son absence, l'algorithme ci-dessus reste la référence et le
   repli.

### AIM-05 — Recadrage et redressement automatiques

1. **Préparation.** Convertir l'image (composite visible ou calque de fond selon l'action) en
   luminance encodée sRGB, réduire à ≤ 512 px de côté (moyenne de blocs déterministe). Ignorer
   les zones totalement transparentes.
2. **Détection d'horizon/inclinaison.** Calculer les gradients par Sobel ; conserver les pixels
   de gradient fort (seuil = percentile 75 des magnitudes, au moins 1 % des pixels) dont
   l'orientation de gradient est proche de l'horizontale (`|angle| ≤ 25°` de la normale
   attendue) ; construire un accumulateur de lignes par transformée de Hough déterministe :
   pour chaque angle `θ ∈ [−15°, +15°]` par pas de 0,25°, projeter les points sur la normale
   `n_θ` (accumulation dans des cases de 1 px, parcours ordonné), mesurer le score = somme des
   magnitudes des pics alignés (top 4 pics, vote cohérent). Choisir l'angle de meilleur score ;
   en cas d'égalité à 1e-6, choisir le plus petit `|θ|` puis l'angle croissant. Si le score
   normalisé < `confidence` 0,35 ou si l'image est trop petite (< 32 px) → angle = 0° (aucun
   redressement hasardeux). Le résultat est un angle borné `[−45°, +45°]` (limite catalogue).
3. **Recadrage.** Si `autoCrop = 1` :
   - **Rogner les bords uniformes** : depuis chaque bord (haut, bas, gauche, droite), retirer
     les lignes/colonnes dont l'écart-type de luminance (et alpha) est inférieur à un seuil
     (1,5 % de dynamique) et dont la couleur moyenne est proche de la bordure ; s'arrêter dès
     qu'une ligne/colonne significative est rencontrée ; conserver au moins 10 % de chaque
     dimension et ne jamais produire un rectangle vide (si tout est uniforme, conserver
     l'image entière) ;
   - **Rectangle inscrit après redressement** : pour l'angle `θ`, calculer le plus grand
     rectangle axis-aligned (rapport libre ou `ratio` imposé du catalogue : ajuster le rapport
     en conservant la plus grande surface centrée dans l'image tournée) entièrement contenu
     dans l'image source après rotation, par géométrie analytique (coins tournés dans
     l'espace source) ; centrer dans l'image (ou décaler selon le trim de bord) ; arrondir les
     coordonnées au pixel entier de façon déterministe.
   - Pour `ratio ≠ Libre`, ajuster le rectangle au rapport demandé (centre conservé, plus
     grand rectangle de ce rapport inscrit dans la zone disponible).
4. **Application non destructive.** Produire une spécification de recadrage/redressement
   (`angle`, rectangle) et l'appliquer via le mécanisme de **recadrage non destructif**
   (ADR-0021, `view` affine) : les calques et pixels sources ne sont pas modifiés ; l'utilisateur
   voit une proposition modifiable (angle, poignées) puis peut valider/annuler ; une entrée
   d'historique unique (« Recadrage automatique — <nom> ») ; `deleteOutside` reste optionnel
   selon le catalogue. Undo restaure exactement la vue et le canevas précédents.
5. **Performance.** Détection sur ≤ 512 px ≤ 200 ms ; application du crop (non destructive) ≤
   2 s sur 12 MP ; aucun calcul d'image en Flutter.

## Cas limites

- AIM-01 : facteur invalide/non fini → défaut ; image vide ou `factor` menant à > 100 MP →
  refus typé sans mutation ; `engine = Serveur` refusé en M8 (aucun appel réseau) ; `face`
  ignoré sans erreur ; image 1×1 ×4 → 4×4 valide ; alpha transparent rééchantillonné en
  prémultiplié sans halo coloré ; undo restaure dimensions/pixels exacts.
- AIM-02 : image 1×1/très petite → masque vide ou plein cohérent sans panique ; image sans
  bordure distincte (sujet touchant tous les bords) → modèle de fond faible, masque
  conservateur (ne pas effacer le sujet : si le fond détecté couvre > 95 % ou < 2 % de
  l'image, appliquer un garde-fou et réduire la sélectivité ou laisser un masque vide avec
  message discret) ; alpha existant : pixels transparents = fond, pas de fuite de couleur ;
  calque verrouillé → refus sans mutation ; masque reste éditable/annulable ; aucun modèle
  ML en M8.
- AIM-03 : image uniforme/noire/blanche → corrections neutres bornées (pas de division par
  zéro, `μ_c` borné par ε ; pas de gain aberrant) ; image déjà équilibrée → paramètres
  proches de l'identité (`strength` limite l'écart) ; alpha 0 ignoré ; pixels saturés protégés
  par `preserveTone` ; undo restaure exactement la pile de réglages avant action ; aucune
  écriture de pixels dans le calque.
- AIM-05 : image sans horizon/texture → score faible → angle 0°, recadrage réduit au trim de
  bords uniformes ou image inchangée ; image carrée/petite (< 32 px) → pas de redressement ;
  rotation proche de ±45° bornée ; contenu transparent ignoré ; aucun pixel source détruit ;
  undo/redo exacts ; un recadrage manuel antérieur est remplacé/empilé selon l'historique
  (snapshot exact).
- Toutes actions : paramètres hors plage/non finis ramenés aux défauts ; aucune dépendance
  ML/ONNX ; aucun appel réseau ; aucun asset/modèle embarqué ; performances bornées et mémoire
  maîtrisée (garde-fous de taille).

## Critères d'acceptation

- [ ] AIM-01 : sur mire synthétique (damier/texte fin), l'agrandissement ×2 produit exactement
      `2w × 2h` pixels, conserve les aplats et les rapports chromatiques, sans crénelage
      excessif (SSIM vs référence bicubique interne et contrôle visuel golden) ; `denoise = 0/1`
      est déterministe ; `face` et `engine = Serveur` respectent le comportement documenté ;
      garde-fou > 100 MP refusé ; undo exact ; 12 MP ×2 ≤ 2 s sur appareil cible.
      **Partiel vérifié** : `super_resolution_facteurs_regles_et_determinisme` (dimensions,
      facteur invalide → ×2, serveur refusé, entrée vide, garde > 100 MP, déterministe,
      `face` sans effet, aplat conservé, alpha prémultiplié, `1×1 ×4`, débruitage optionnel) ;
      intégration session/FFI/UI : `super_resolution_agrandit_annule_et_retablit_exactement`,
      `super_resolution_refuse_serveur_et_garde_fou_100_mp_sans_mutation`,
      `super_resolution_facteur_invalide_revient_a_deux_et_1_5_est_accepte`,
      `super_resolution` MockSession/FFI/panneau. **Reste** : pas de SSIM vs bicubique ni
      golden visuel, pas de mesure 12 MP ×2 du moteur Lanczos-3 (le benchmark ne mesure que
      Nearest/Bilinear), qualité classique sans détail inventé.
- [ ] AIM-02 : sur mires synthétiques (objet uni sur fond uni, fond dégradé, sujet à motif
      proche du fond non connecté au bord), le fond est retiré, le sujet conservé, le masque
      produit est doux sur les bords, éditable et non destructif ; deux exécutions donnent un
      masque identique octet pour octet ; garde-fous extrêmes respectés ; ≤ 2 s sur 12 MP ;
      aucun modèle ML utilisé.
      **Partiel vérifié** : cœur `masque_de_fond_*` (sujet central, bords doux/raffinés,
      déterminisme octet, tolérance bornée, canevas transparent, sujet isolé, garde-fou sujet
      plein) ; intégration `suppression_de_fond_produit_un_masque_doux_editable_et_annulable`,
      `suppression_de_fond_refuse_sans_mutation_calque_verrouille_ou_non_raster`, MockSession/
      FFI/panneau (refus non raster/verrouillé, masque + undo/redo, pixels sources intacts,
      `sample_all`). Benchmark hôte `background_mask` 472,3 ms (fonction pure). **Reste** :
      pas de test d'édition manuelle du masque après action, pas de golden ni d'Android, pas de
      matting cheveux/ML (M11).
- [ ] AIM-03 : sur mire sur/sous-exposée ou à dominante colorée, les réglages calculés
      rapprochent la médiane de luminance de la cible et neutralisent la dominante sans
      écrêter massivement les hautes lumières (`preserveTone`) ; sur image déjà neutre, les
      corrections restent proches de l'identité ; une seule entrée d'historique ; réglages
      non destructifs modifiables/annulables ; reproductibilité exacte des paramètres.
      **Partiel vérifié** : analyse `amelioration_auto_*` (bornes, déterminisme, sombre/clair,
      contraste, dominante chaude refroidie, neutre ≈ identité, pastel → vibrance/saturation,
      `strength=0` neutre, `preserveTone` limite l'exposition, alpha < 0,5 ignoré, NaN →
      défauts) ; intégration `amelioration_automatique_ajoute_des_reglages_non_destructifs_et_
      une_entree` (whiteBalance/exposure/levels/vibrance ajoutés comme réglages M5, une entrée
      « Amélioration automatique — <nom> », pixels intacts, undo/redo) et
      `amelioration_automatique_sur_image_neutre_reste_bornee`, MockSession/FFI/panneau.
      **Reste** : pas de mesure du rendu effectif (médiane de luminance après application) ni
      de golden perceptuel ; heuristique sans sémantique.
- [ ] AIM-05 : sur mire avec horizon incliné de +5° (resp. −7°), l'angle détecté est à ±0,5°
      près et le rectangle inscrit ne contient aucun pixel hors image après rotation ; sur
      image sans horizon, angle = 0° ; le recadrage est non destructif (pixels sources
      restaurés exactement par undo) ; ratio imposé respecté à ±1 px ; ≤ 2 s sur 12 MP.
      **Partiel vérifié** : cœur `redressement_auto_*`/`recadrage_auto_*` (+5/−7/0 dans ±0,5°,
      autres ±1,5°, < 32 px → 0°, damier → 0°, borné ±45°, bords uniformes rognés, rectangle
      inscrit dans l'image pour Libre/16:9/1:1, ratio ±1 px, NaN → 0) ; intégration
      `recadrage_automatique_non_destructif_et_annulable`,
      `recadrage_automatique_sans_horizon_reste_prudent`, MockSession/FFI/panneau (crop affine
      non destructif, composé au crop existant, undo). **Reste** : pas de mesure 12 MP
      ≤ 200 ms/≤ 2 s, pas de golden, pas de détection sémantique de scène.
- [ ] Déterminisme global : aucune horloge, aucun RNG non seedé/haché, aucun réseau, aucun
      modèle/ONNX requis ; résultats identiques sur deux exécutions et sur machines
      différentes ; preview/final cohérents.
      **Partiel vérifié** : fonctions pures déterministes testées sur mires, aucun
      RNG/horloge/réseau/ONNX dans le module/integration ; multi-machines et preview/final non
      testés.
- [ ] M11-ready : aucune API M8 ne fige l'absence de ML (un port optionnel pourra être branché
      sans casser les commandes) ; le repli classique reste testé comme référence.
      **Partiel** : types d'options et refus `Serveur` préparent M11 ; aucune interface de port
      `pixelity-ml` ni modèle/branchement n'existe encore ; repli classique testé.
- [x] UI : actions atteignables en ≤ 3 gestes, cibles ≥ 48 dp, indicateurs de progression pour
      les opérations longues, messages clairs pour les refus/garde-fous, aucun libellé de
      marque ; `flutter analyze` sans avertissement.
      **Vérifié** : panneau `AutoActionsPanel` via menu Plus (2 gestes) puis bouton d'action
      (3e geste), 4 actions avec paramètres, boutons `minimumSize.fromHeight(48)`,
      `LinearProgressIndicator` pendant `_busy`, toasts succès/`lastErrorMessage` (ex. serveur
      refusé, 100 MP, verrouillé/non raster), test panneau `ouvre le panneau et déclenche les
      quatre actions` ; `flutter analyze` sans problème ; aucun libellé de marque. (Pas de test
      TalkBack ni appareil réel.)

## Écarts constatés lors de l'audit (2026-12-16, base `bc51d9a`)

- **Intégration livrée** : commandes session `AutoEnhance`, `RemoveBackground`, `AutoCrop`,
  `SuperResolution` ; FFI `auto_enhance`, `remove_background`, `auto_crop`, `super_resolution`
  et DTO ; `PixelitySession`/`FfiSession`/`MockSession` ; panneau `AutoActionsPanel` via menu
  Plus. Effets non destructifs : AIM-03 ajoute des réglages M5 (whiteBalance wrappé,
  exposure/contraste, levels inBlack/inWhite/gamma, vibrance/saturation) ou une exposition
  neutre si image neutre, une entrée d'historique, aucune écriture de pixels ; AIM-02 écrit un
  masque doux `Mask` sur calque raster non verrouillé (refus `not_raster_layer`/
  `layer_locked`, `sample_all` lit le composite, undo/redo) ; AIM-05 applique `CropSpec`
  (composé au crop existant, angle auto Hough ou manuel ±45°, `auto_crop`, ratios), non
  destructif ; AIM-01 agrandit le document et tous les calques raster par
  `super_resolution_grid` (Lanczos-3), redimensionne masques/sélection et met à l'échelle
  transformations, vecteurs, textes, styles, clips et crop ; `face` ignoré, `Serveur` refusé
  (`super_resolution_server_unavailable`), garde 100 MP (`super_resolution_too_large`), undo/
  redo exacts.
- **Limites** :
  - AIM-01 : agrandissement en grille dense (pic mémoire potentiel ×4, garde 100 MP seulement
    sur les dimensions), pas de rendu tuilé/halo ; la super-résolution est aussi disponible
    comme réglage M5 (`superResolution`) où elle n'applique qu'un prétraitement en place
    (débruitage léger + renforcement) sans redimensionner, la délégation
    `apply_super_resolution` portant le moteur complet ; qualité classique Lanczos-3 sans
    détail inventé, pas de mesure Lanczos 12 MP.
  - AIM-02 : pas de matting cheveux/ML, pas de retouche dédiée du masque après coup au-delà
    des outils existants, garde-fous conservateurs.
  - AIM-03 : heuristique sans sémantique ; pas de test du rendu effectif rapprochant la
    médiane de 0,18 ; l'image neutre ajoute tout de même une instance d'exposition neutre.
  - AIM-05 : pas de détection sémantique de scène (peut échouer sur scènes sans horizon) ;
    pas de mesure de performance 12 MP.
  - Performances : `auto/denoise_grid` 437 ms et `auto/deband_grid` 205 ms du benchmark
    portent sur les anciens utilitaires `auto_retouch` simplifiés, pas sur les opérateurs M5
    réécrits ; `background_mask` 472,3 ms (hôte) ; `upscale_nearest` 127,6 ms et
    `upscale_bilinear` 902,3 ms (hôte, campagnes antérieures pour ces lignes) ; aucune mesure
    Android, ni de `super_resolution_grid`, `detect_straighten_angle`,
    `analyze_auto_enhance` en 12 MP.
- **Vérifications** : `m8_auto_retouch.rs` 16, `pixelity-app/tests/m8_auto_actions.rs` 9, FFI
  `m8_actions_automatiques_via_le_pont` 1, Flutter `m8_auto_actions_test.dart` 6 (MockSession
  4, panneau 1, pont FFI 1). Voir `docs/M8.md` §3–§4.4.

## Différences assumées

- **Classique d'abord** : en M8, super-résolution, détourage et amélioration automatique sont
  des heuristiques classiques déterministes (Lanczos-3 + léger renforcement, modèle de fond
  par bordure + propagation géodésique + raffinement guidé, statistiques + réglages M5,
  gradients + Hough + rectangle inscrit) et non des réseaux de neurones. La qualité est
  prévisible et reproductible mais inférieure à un modèle entraîné sur les cas difficiles
  (cheveux fins, arrière-plans complexes, super-résolution de détails réels, visages) : M11
  pourra les améliorer derrière un port optionnel avec repli intégral sur M8.
- La détection d'horizon M8 ne fait pas de sémantique de scène (elle peut échouer sur des
  scènes sans ligne horizontale ou avec plusieurs horizons) et renvoie prudemment 0° ; le
  recadrage automatique est conservateur (bords uniformes + rectangle inscrit), sans détection
  de points d'intérêt/salience.
- `face` (super-résolution) et `engine = Serveur` sont conservés dans le catalogue pour la
  compatibilité mais explicitement sans effet/refusés en M8 ; aucun serveur, aucun
  téléchargement.
- Les réglages `superResolution` (M5) étaient une identité documentée sans modèle : M8
  fournit l'implémentation classique via `auto_retouch`/resample, en conservant les contrôles.
- AIM-04 (correspondance de couleurs) et RTC-10 (décontamination) restent V2 hors du lot M8
  (descripteur statistique M5 existant pour `colorMatch`).
- Les seuils et formules (k-means déterministe, coût géodésique, percentiles, grille Hough,
  rectangle inscrit) sont définis par nous ; les concepts sous-jacents sont publics.

## Adaptations Android

- Actions accessibles depuis le panneau principal/Plus et les menus contextuels du calque
  (≤ 3 gestes) : « Supprimer le fond », « Améliorer automatiquement », « Recadrer/redresser
  automatiquement », « Super-résolution… » ; cibles ≥ 48 dp, libellés génériques.
- Traitement sur le thread de travail Rust avec indicateur discret si > 200 ms et annulation
  possible si l'utilisateur quitte/annule ; preview basse résolution pour AIM-02/AIM-05 puis
  résultat final identique aux formules ; retour haptique léger en fin d'action optionnel ;
  TalkBack annonce l'action, le résultat (ex. angle détecté, dimensions) et l'état du masque.
- Mode tablette/landscape : panneaux et dialogues adaptés ; aucun geste propriétaire ; aucune
  connexion réseau pour ces actions.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-15 | M8 | Fiche rédigée, implémentation en cours | `docs/analysis/specs/M8/AIM-02-03-05-actions-automatiques.md`, [ADR-0033](../../../adr/0033-retouche-classique-m8-et-effets.md), `core/pixelity-core/src/auto_retouch.rs` (socle M8), `core/pixelity-core/src/adjustments.rs` (opérateurs M5 réutilisés), ADR-0021 (crop non destructif). |
| 2026-12-16 | Audit après fusion (`bc51d9a`) | AIM-01/02/03/05 intégrés session/FFI/Dart/UI, non destructifs et annulables ; limites classiques, pas de golden/12 MP/Android | `m8_auto_retouch.rs` 16 verts, `pixelity-app/tests/m8_auto_actions.rs` 9 verts, FFI 1 test M8 actions, Flutter `m8_auto_actions_test.dart` 6 verts (dont FFI Dart), benchmark hôte `background_mask` 472,3 ms ; voir `docs/M8.md` §3, §4.4, §4.6. |
