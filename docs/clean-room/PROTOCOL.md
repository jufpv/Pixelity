# Protocole clean-room

Objectif : produire une réimplémentation **indépendante** des capacités de Pixelmator Pro,
dont la conception découle uniquement d'informations publiques et d'observations licites.

Ce document est opposable : il fait partie des critères de la porte G0 et il est révisé à chaque jalon.

---

## 1. Ce que « clean-room » signifie ici

Une clean-room classique sépare deux équipes :

- l'**analyste**, qui observe le produit et écrit une spécification ;
- l'**implémenteur**, qui ne voit jamais le produit ni son code, seulement la spécification.

En solo, cette étanchéité est impossible. Nous la remplaçons par une **séparation documentaire
et temporelle** :

1. l'observation produit **uniquement des documents** (`docs/analysis/`), jamais du code ;
2. le code ne fait référence qu'à ces documents, jamais à `reference/` ;
3. aucune session de développement ne commence par « regarder l'app puis coder » : la fiche de spec
   est écrite avant, relue, datée ;
4. `reference/` est **gitignored** et n'est jamais une dépendance de build, de test ou d'exécution.

C'est une garantie de **traçabilité**, pas une immunité juridique. Les risques de marque et de brevet
sont traités séparément (§5).

---

## 2. Interdits absolus

| Interdit | Pourquoi |
|---|---|
| Décompiler, désassembler, dumper la mémoire ou les ressources de l'app | Contournement de mesures techniques, contrefaçon |
| Extraire icônes, illustrations, polices, sons, templates, presets livrés avec l'app | Droits d'auteur |
| Rétro-ingénierie du format `.pxd` ou de tout format non documenté publiquement | Secret industriel / contrefaçon |
| Copier du code, des noms d'API internes, des structures de fichiers propriétaires | Contrefaçon |
| Reprendre des textes de documentation au-delà d'une citation courte | Droit de reproduction |
| Utiliser la marque « Pixelmator » dans le nom, l'UI, le store, la doc publique | Droit des marques |
| Imiter les éléments protégés d'identité visuelle (icône, splash, style graphique distinctif) | Concurrence déloyale |

## 3. Autorisé

| Autorisé | Cadre |
|---|---|
| Lire le guide utilisateur, le site, les notes de version | Documentation publique |
| Capturer des écrans de l'application pour analyse interne | Observation d'un comportement, usage interne, hors dépôt |
| Regarder des tutoriels vidéo publics | Documentation publique |
| Mesurer les comportements (temps, plages de réglage, raccourcis) | Observation |
| Réutiliser des formats **publics** (PNG, JPEG, ICC, SVG, PSD spécifié par Adobe, ONNX) | Standards ouverts |
| Utiliser des bibliothèques open source permissives | Licences vérifiées (`cargo-deny`) |
| S'inspirer de **concepts fonctionnels** (calques, masques, courbes) | Idées non protégeables |

## 4. Journal de preuves

Chaque fonctionnalité implémentée possède une fiche `docs/analysis/specs/<ID>.md` contenant :

```markdown
# ADJ-05 — Courbes

- Statut : spécifié | implémenté | validé
- Sources : G:curves (guide v5.0, consulté 2026-12-14), A (fiche App Store, capture 2026-12-14)
- Observation : capture `reference/captures/2026-12-14/adj-curves-default.png` (hors dépôt)
- Intention : correction tonale par courbe, par canal, non destructive
- Entrées / sorties : …
- Paramètres observés : nom, plage, défaut, pas, unité
- Cas limites : …
- Critères d'acceptation : …
- Différences assumées : …
```

Règles de rédaction :

- pas de capture d'écran committée, seulement son **chemin relatif hors dépôt** et son hash ;
- pas de texte copié ; reformulation systématique, citation courte si nécessaire (≤ 25 mots, guillemets, source) ;
- pas de vocabulaire de marque dans les libellés destinés à l'utilisateur.

## 5. Marque, brevets, publication

- Nom de produit, icône, splash, captures de store : **création originale**.
- Mentions : « projet indépendant, non affilié à Apple » dans le README et la fiche store.
- Ne pas se présenter comme « clone de Pixelmator » dans la communication publique :
  le positionnement est « éditeur d'images par calques ».
- Avant la première publication : revue des libellés, de l'iconographie et des polices embarquées
  (licences OFL uniquement, ou polices système via API).
- Brevets : ne pas chercher à reproduire des interactions revendiquées ; privilégier des solutions
  d'ergonomie tactile propres. En cas de doute sur une interaction précise, documenter l'alternative.

## 6. Hygiène du dépôt

- `.gitignore` exclut `/reference/`, `*.pxd`, les captures et tout asset extrait.
- Un hook `pre-commit` (à ajouter en M1) refuse les fichiers de `reference/` et les images non déclarées.
- Les goldens committés sont des **sorties de notre moteur**, générées par nos soins, sur des
  documents dont nous détenons les droits (synthétiques ou photos sous licence libre attribuée).
- Aucune dépendance de build ne pointe vers `reference/` : `cargo build` et `flutter build`
  doivent réussir sur une machine vierge, sans matériel de référence.

## 7. Checklist par jalon

- [ ] Toutes les fonctionnalités du jalon ont une fiche `specs/` avec sources datées
- [ ] Aucune capture ni asset propriétaire dans l'historique Git (`git log --stat` vérifié)
- [ ] Les goldens sont reproductibles sans l'application de référence
- [ ] Les libellés UI sont propres (aucune reprise de marque)
- [ ] Les licences des nouvelles dépendances sont compatibles (`cargo deny check licenses`)
- [ ] Les écarts assumés sont documentés (pas de « TODO implicite »)
