# Collecte et exploitation des captures de référence

Les captures servent à **observer** des états d'interface et des réglages. Elles ne sont jamais
committées, jamais embarquées, jamais nécessaires au build.

---

## 1. Sources

| # | Source | Ce qu'on y prend | Méthode |
|---|---|---|---|
| S1 | Guide utilisateur Apple (`support.apple.com/guide/pixelmator-pro`) | états d'écran par fonction, libellés de paramètres | `tools/refcap.mjs` (pages + images), captures manuelles |
| S2 | Site produit (`pixelmator.com/pro`) | hero, montages, ordre de mise en avant | `tools/refcap.mjs` |
| S3 | Fiches App Store Mac / iPad | captures officielles haute résolution, séquence | téléchargement manuel ou script |
| S4 | Tutoriels vidéo officiels | séquences d'usage, états intermédiaires | captures d'images clés manuelles |
| S5 | Application de référence sur Mac | états non documentés : valeurs par défaut, bornes, erreurs | captures d'écran manuelles, fenêtre à taille fixe |
| S6 | Nos propres écrans (plus tard) | comparaison de parité | captures automatisées Flutter / adb |

**Jamais** : dump de ressources de l'app, extraction d'assets, captures de code source.

## 2. Arborescence locale

```
reference/                      # gitignored
├── manifest.json
├── captures/
│   └── 2026-12-14/
│       ├── guide__curves__default__w1920.png
│       ├── guide__layers-panel__open__w1920.png
│       └── app__blend-mode-menu__open__mac-w1440.png
└── notes/
    └── 2026-12-14-observation-blend-modes.md
```

## 3. Convention de nommage

```
<origine>__<domaine>-<état>__<variante>__<viewport>__<date>.png
```

| Segment | Valeurs |
|---|---|
| origine | `guide`, `site`, `store`, `video`, `app` (application de référence), `ours` |
| domaine-état | `curves-default`, `layers-panel-open`, `blend-mode-menu` |
| variante | `light`, `dark`, `hover`, `disabled`, `error`, ou vide |
| viewport | `w1920`, `mac-w1440`, `ipad-11`, `phone-412` |
| date | `YYYY-MM-DD` |

Règles : minuscules, ASCII, `-` à l'intérieur d'un segment, `__` entre segments, pas d'espaces.
Une capture = un fichier ; une planche de montage est refusée (on recadre).

## 4. Manifeste

`reference/manifest.json`, une entrée par fichier :

```json
{
  "generated_at": "2026-12-14T09:12:00Z",
  "app_version_observed": "à relever le jour de la capture",
  "macos_version_observed": "26.x",
  "entries": [
    {
      "file": "captures/2026-12-14/guide__curves__default__w1920.png",
      "source_url": "https://support.apple.com/guide/pixelmator-pro/pix0accab39b/mac",
      "origin": "guide",
      "feature": "ADJ-05",
      "state": "default",
      "viewport": { "width": 1920, "height": 1080 },
      "captured_at": "2026-12-14T09:12:00Z",
      "sha256": "…",
      "notes": "courbe par défaut, 2 points, aucun canal sélectionné"
    }
  ]
}
```

Champs obligatoires : `file`, `source_url`, `origin`, `feature` (ID de `FEATURES.md`), `state`,
`captured_at`, `sha256`. `app_version_observed` est requis pour `origin: app`.

## 5. Outil `tools/refcap.mjs`

```bash
node tools/refcap.mjs list                 # affiche les sources déclarées
node tools/refcap.mjs fetch --date 2026-12-14
node tools/refcap.mjs manifest             # reconstruit le manifeste et calcule les hashes
```

- lit `reference/sources.txt` (une URL par ligne, `#` pour les commentaires) ;
- télécharge le HTML, en extrait les images `ipcdn-web.apple.com`, et les enregistre sous
  `reference/captures/<date>/guide__<slug>__<n>.<ext>` ;
- n'écrit **que** dans `reference/`, refuse de s'exécuter si le répertoire cible sort de `reference/` ;
- refuse de committer : rappel affiché si `git status` voit des fichiers de `reference/`.

Cas S5 (application de référence) : captures manuelles, fenêtre redimensionnée à `mac-w1440`,
thème sombre, échelle 2×, puis renseignement manuel de l'entrée correspondante.

## 6. Exploitation

1. **Extraction de paramètres** : pour chaque fiche `specs/`, relever les contrôles visibles
   (nom, plage, défaut, pas, unité) et les gestes. Consigner dans la fiche, pas dans une capture.
2. **États critiques** : par défaut, modifié, désactivé, erreur, vide, sélection multiple.
3. **Comparaison d'UI** : checklist de présence/hiérarchie, jamais de diff pixel à pixel
   (les cibles et la densité diffèrent entre macOS et Android).
4. **Comparaison de rendu** : ne se fait pas sur ces captures, mais sur les goldens du moteur
   (voir `docs/PLAN.md` §7.1).

## 7. Durée de conservation

- Conservation locale tant que la fonctionnalité n'est pas validée.
- À la clôture d'un jalon : archiver le manifeste (committable, sans binaires) et purger les binaires
  devenus inutiles.
- Le manifeste committé ne contient **aucun** chemin absolu ni information personnelle.
