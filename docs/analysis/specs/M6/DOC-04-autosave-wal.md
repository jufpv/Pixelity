# DOC-04 — Autosave et reprise après crash (journal WAL)

- Statut : implémenté (jalon M6 en cours d'implémentation)
- Domaine : documents
- Cible : V1
- Jalon : M6

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:save-close — https://support.apple.com/guide/pixelmator-pro/save-close/mac | 2026-12-14 | Guide v5.0 : conservation des modifications en cours et enregistrement explicite du document (reformulé). |
| SRC-02 | G:settings — https://support.apple.com/guide/pixelmator-pro/settings/mac | 2026-12-14 | Guide v5.0 : préférences de sauvegarde automatique et d'intervalle (reformulé ; comportement propre défini par nous). |
| SRC-03 | `docs/FEATURES.md` §1 (DOC-04, source O) et §12 (UI-11) | 2026-12-14 | DOC-04 autosave et reprise après crash (source O, V1, journal WAL) ; UI-11 préférences. |
| SRC-04 | `docs/ARCHITECTURE.md` §3.2, §5, §8.1, `docs/adr/0004-*.md` | 2026-12-14 | Journal de reprise après crash, port `DocumentJournal`, `record` appelé après chaque lot de commandes appliqué avec succès, stockage séparé du `.imgn`. |
| SRC-05 | `core/imagin-io/src/wal.rs`, `core/imagin-app/src/ports.rs`, `core/imagin-app/src/archive.rs` | 2026-12-14 | Contrat : `WalJournal { path }`, `new`, `path`, `append(generation, archive)`, `append_bytes(generation, payload)`, `recover_last() -> Option<(u64, Vec<u8>)>`, `recover_archive() -> Option<SessionArchive>`, `reset()`, implémentation `DocumentJournal::record`, `SessionArchive` complet. |
| SRC-06 | `core/imagin-app/src/session.rs`, `ui/lib/domain/session.dart`, `ui/lib/features/settings/settings_screen.dart` | 2026-12-14 | Préférences `autosave` (défaut vrai), `autosave_seconds` (défaut 60, curseur 15..300 s pas 15), contrat Dart `configureStorage(directory)` et `recoverAutosave()`, action « Dossier de travail » dans les réglages. |
| SRC-07 | `core/imagin-core/src/document.rs`, `ui/lib/features/settings/settings_screen.dart` | 2026-12-14 | Libellé UI « Sauvegarde automatique — Journal de reprise après fermeture brutale ». |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Ne jamais perdre le travail d'édition en cours si l'application est fermée brutalement ou si
le processus est tué : chaque lot de modifications appliqué par la session est journalisé dans
un fichier append-only vérifié par CRC32, et au démarrage suivant l'application reprend la
dernière trame complète et valide, en ignorant proprement une queue tronquée ou corrompue.
Après un enregistrement explicite réussi, le journal est vidé.

## Comportement attendu

- Entrées : `SessionArchive` (état documentaire complet, identique à celui du `.imgn`) et
  numéro de génération `u64` fournis par l'acteur ; chemin de journal `<storage_dir>/autosave/wal.imgn` ;
  préférences `autosave` et `autosaveSeconds` ; répertoire configuré par
  `configureStorage(directory)` (Android : `getStorageDir`).
- Sorties : trame journalisée sur disque (magie + génération + longueur + CRC32 + archive
  `.imgn`), `recover_last() -> Option<(generation, payload)>`, `recover_archive() ->
  Option<SessionArchive>`, `reset()` ; en cas d'erreur `IoError` typée (`io_error`,
  `unsupported_wal`, `corrupt_archive`).
- Non destructif : oui — le journal est un miroir d'autosave ; il ne modifie jamais l'état
  de session en mémoire, ne crée aucune entrée d'historique et n'altère pas le document
  lorsqu'il est écrit. La reprise restaure un document complet dans une nouvelle session
  (historique undo neuf, état marqué non enregistré tant que l'utilisateur n'a pas sauvegardé
  explicitement).
- Interaction avec : acteur de session (`DocumentJournal`), format `.imgn` (la charge utile
  de chaque trame est une archive `.imgn` complète), enregistrement explicite SAF (reset),
  préférences de stockage, sécurité disque/mémoire.

## Paramètres

### Trame WAL

| Nom | Type | Taille / plage | Valeur | Remarque |
|---|---|---|---|---|
| Magie | 4 octets ASCII | `49 4D 47 57` (`"IMGW"`) | fixe | Identifie une trame valide ; toute autre valeur interrompt la lecture. |
| `generation` | entier `u64` little-endian | 0..`u64::MAX` | croissant | Numéro de génération de session, incrémenté à chaque lot journalisé. |
| `payload_length` | entier `u32` little-endian | ≤ 512 Mio | — | Longueur exacte de la charge utile en octets. |
| `crc32` | entier `u32` little-endian | — | IEEE 802.3 | CRC32 (polynôme `0xEDB88320`, init `0xFFFF_FFFF`, inversion finale) calculé sur la charge utile seule. |
| `payload` | octets | `payload_length` | — | Pour `append` : octets `.imgn` produits par `write_archive` ; pour `append_bytes` (tests) : charge arbitraire. |
| En-tête | 20 octets | offsets `0..4`, `4..12`, `12..16`, `16..20` | — | Taille totale d'une trame = `20 + payload_length`. |

### Préférences et stockage

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `autosave` | booléen | vrai / faux | vrai | — | — | Active l'écriture des trames et la reprise au démarrage ; faux ⇒ `record` est un no-op sans erreur. |
| `autosaveSeconds` | entier | 15..300 | 60 | 15 | s | Intervalle de consolidation/rafraîchissement d'un enregistrement complet ; ne retarde jamais l'écriture d'un lot. |
| `storage_dir` | chemin | répertoire accessible en écriture | répertoire interne de l'application (`filesDir`) | — | — | Configuré par `configureStorage` ; sous-dossier `autosave/`. |
| Chemin WAL | fichier | `<storage_dir>/autosave/wal.imgn` | créé à la demande | — | — | Un seul journal actif (document courant) en M6. |
| Taille max trame | octets | ≤ 512 Mio | — | — | — | Au-delà : erreur d'écriture/lecture, trame non tronquée. |
| Taille max journal | octets | 1 Gio | — | — | — | Au-delà : consolidation atomique en conservant la dernière trame. |
| Écriture | durabilité | `flush` + `sync_data()` | — | — | — | Chaque trame est synchronisée avant d'être considérée écrite. |

## Algorithme / format de référence

Défini par nous, sans lien avec un format propriétaire.

1. **Format d'une trame** : chaque trame est un enregistrement contigu, écrit en
   little-endian :
   ```
   offset 0   : magie      "IMGW" (4 octets)
   offset 4   : generation u64 LE (8 octets)
   offset 12  : length     u32 LE (4 octets)
   offset 16  : crc32      u32 LE (4 octets)
   offset 20  : payload    [u8; length] (archive .imgn ou octets de test)
   ```
   Le CRC32 couvre exactement les `length` octets de `payload` (pas l'en-tête) ; le calcul
   utilise la table standard IEEE 802.3. Une trame est **complète** si le fichier contient
   les 20 octets d'en-tête, que `length ≤ 512 Mio` et qu'il reste au moins `length` octets
   après l'en-tête ; elle est **valide** si en plus le CRC32 recalculé égal au `crc32` stocké
   et si `payload` se décode (pour `recover_archive`) en `SessionArchive` valide via
   `read_archive`.
2. **Ouverture et répertoire (`new`, `configureStorage`)** :
   - `configureStorage(directory)` crée `directory` et `directory/autosave` si nécessaire,
     vérifie l'écriture, positionne le chemin `autosave/wal.imgn` et l'utilise pour les
     appels suivants ; un répertoire configuré après le démarrage remplace le chemin
     précédent (le WAL existant n'est pas supprimé) ;
   - `WalJournal::new(path)` retient le chemin sans créer le fichier ; l'ouverture effective
     (`append`, `reset`) crée les dossiers parents si besoin ;
   - un chemin non fichier/invalide ou un répertoire non inscriptible produit `io_error`
     (ou `unsupported_wal` si le chemin est structurellement inexploitable).
3. **Écriture (`append`, `record`, `append_bytes`)** :
   - si `autosave` est faux, l'acteur n'appelle pas `record` (et l'adaptateur peut renvoyer
     `Ok(())` sans écrire) ;
   - `append(generation, archive)` sérialise d'abord l'archive avec
     `imgn::write_archive(archive)` (erreur propagée en `IoError`) puis appelle
     `append_bytes(generation, &payload)` ;
   - `append_bytes` vérifie `payload.len() ≤ 512 Mio`, calcule le CRC32, construit l'en-tête,
     ouvre le fichier en append binaire (création si absent), écrit en une passe l'en-tête et
     la charge utile, appelle `flush` puis `sync_data()` (et `sync_all` à la création du
     fichier), et ne retourne `Ok(())` qu'après synchro ;
   - l'acteur appelle `record(generation, archive)` sur le thread d'E/S (ou hors thread UI)
     **après chaque lot de commandes appliqué avec succès** produisant un nouvel état
     documentaire : un lot sans commande acceptée ou uniquement des commandes de vue non
     persistées ne produit pas de trame ; un lot refusé (erreur typée) ne produit ni
     génération ni trame ;
   - la génération est celle de l'état publié (compteur monotonique de session) ; elle est
     écrite telle quelle dans l'en-tête, sans réordonnancement ;
   - `autosaveSeconds` déclenche une **consolidation** si le journal devient volumineux ou
     après l'intervalle sans nouvel échange : réécriture atomique d'un nouveau fichier
     temporaire contenant la dernière trame valide, `fsync`, `rename` sur `wal.imgn` ; cette
     consolidation ne remplace jamais l'écriture immédiate d'un lot ;
   - coût : chaque trame embarque une archive `.imgn` **complète** (pas de delta), donc le
     coût d'une écriture est proportionnel à la taille de l'archive (tuiles incluses) ;
     l'acteur regroupe les commandes par lot FIFO pour ne pas écrire une trame par
     échantillon de curseur ou de pinceau ; si l'écriture échoue (disque plein, permission),
     l'erreur typée est remontée à la session pour signalement non bloquant sans annuler la
     commande déjà appliquée en mémoire.
4. **Reprise (`recover_last`, `recover_archive`)** :
   - si le fichier n'existe pas, est vide ou fait moins de 20 octets : `Ok(None)` ;
   - parcourir le fichier séquentiellement à partir de l'offset 0 : lire l'en-tête ; si la
     magie n'est pas `IMGW`, si `length > 512 Mio` ou si `offset + 20 + length` dépasse la
     taille du fichier, la trame est tronquée/corrompue : **arrêter** le parcours et ignorer
     toute la queue (aucune tentative de resynchronisation au-delà, le journal étant
     append-only) ;
   - si le CRC32 ne correspond pas, la trame est corrompue : arrêter le parcours et ignorer
     la queue ;
   - sinon retenir cette trame comme dernière trame valide et avancer de
     `20 + length` octets ; continuer jusqu'à la fin ou jusqu'à la première trame invalide ;
   - `recover_last()` renvoie `Ok(Some((generation, payload)))` de la dernière trame complète
     et CRC-valide, ou `Ok(None)` si aucune trame valide n'existe ;
   - `recover_archive()` applique le même parcours et décode chaque charge utile valide par
     `imgn::read_archive` ; si une trame CRC-valide mais dont l'archive est indécodable est
     rencontrée en queue, elle est considérée comme invalide et seule la dernière archive
     décodable antérieure est renvoyée ; si aucune archive valide n'existe, `Ok(None)` ;
   - une erreur d'E/S autre qu'une fin de fichier (lecture impossible, permission) renvoie
     `io_error` ; une corruption de queue n'est jamais une erreur : elle est ignorée
     silencieusement et signalée éventuellement à la session pour diagnostic ;
   - la reprise charge l'archive dans une session neuve, marque le document comme récupéré
     (non enregistré, `dirty = true`), crée une pile d'historique neuve et laisse le journal
     en place : les éditions suivantes s'ajoutent avec une génération supérieure ; le
     journal n'est vidé qu'après un enregistrement explicite réussi ou un rejet explicite
     de la reprise par l'utilisateur.
5. **Remise à zéro (`reset`)** :
   - appelée après un enregistrement explicite `.imgn` réussi (SAF ou stockage local) et
     après abandon explicite d'une session récupérée ;
   - ouvre le journal en écriture, le tronque à 0 octet (`set_len(0)`), `sync_all()`, et
     rend `Ok(())` ; si le fichier n'existe pas, `Ok(())` sans erreur ; une erreur d'E/S
     renvoie `io_error` sans corrompre le reste ;
   - une annulation du dialogue d'enregistrement ou un échec d'écriture du `.imgn` n'appelle
     **pas** `reset` : le journal reste récupérable.
6. **Erreurs typées** :
   - `io_error` : écriture/lecture/synchro/truncate impossible, disque plein, permission,
     répertoire absent non créable ;
   - `unsupported_wal` : chemin de journal invalide ou fonctionnalité indisponible sur la
     plateforme ;
   - `corrupt_archive` : archive `.imgn` invalide rencontrée hors trame (ou erreur de
     sérialisation amont propagée) ; une queue WAL corrompue n'émet pas cette erreur mais est
     ignorée ;
   - les erreurs sont converties en `SessionError { code, message, detail }` par
     l'implémentation `DocumentJournal::record`, sans panique.

## Cas limites

- Journal absent, vide ou de moins de 20 octets : reprise `None`, aucun message d'erreur,
  démarrage normal.
- Queue tronquée dans l'en-tête (moins de 20 octets restants), dans la charge utile (longueur
  annoncée supérieure au reliquat) ou entre deux trames : la dernière trame complète et
  valide précédente est reprise ; la queue est ignorée.
- CRC32 incorrect sur la dernière trame (bit-flip, écriture partielle) : trame ignorée, reprise
  de la trame valide précédente ; aucune erreur bloquante.
- Corruption au milieu du fichier suivie de données ultérieures : le parcours s'arrête à la
  première trame invalide et toutes les trames suivantes sont ignorées (pas de
  resynchronisation hasardeuse), conformément à la sémantique append-only.
- `payload_length` absurde (proche de `u32::MAX`) : refusée par la borne 512 Mio et/ou la
  vérification de taille fichier, donc traitée comme queue corrompue, sans allocation.
- Génération 0, générations non strictement croissantes ou répétées après corruption : la
  reprise renvoie la dernière trame valide par position ; la génération est une métadonnée
  de traçabilité, pas un critère de rejet de trame.
- Archive vide (`SessionArchive::default()`, sans document) journalisée : trame valide,
  `recover_archive` renvoie une archive vide ; la session décide de ne pas rouvrir d'éditeur.
- Disque plein ou coupure pendant `append` : la trame partielle reste en queue, ignorée à la
  reprise suivante ; l'état mémoire n'est pas corrompu ; l'erreur est remontée.
- Coupure pendant `reset` ou `consolidation` : `set_len(0)` laisse un journal vide (reprise
  `None`) ; la consolidation utilise temporaire + `fsync` + `rename`, donc l'ancien journal
  reste valide jusqu'au renommage.
- `autosave = false` : aucune nouvelle trame n'est écrite ; le journal existant n'est plus mis
  à jour ; au démarrage, la reprise n'est tentée que si l'option est active (ou le journal
  est ignoré tant que l'option est désactivée).
- Éditions très fréquentes (glissement de curseur, trait de pinceau) : plusieurs commandes
  sont appliquées dans un même lot par l'acteur, une seule trame est écrite par lot ; le
  coût par trame reste proportionnel à la taille de l'archive complète, borné par la
  consolidation.
- Document 12 MP multi-calques : l'archive peut être volumineuse ; la trame est écrite hors
  thread UI et la taille max de trame/journal protège contre les écritures incontrôlées.
- Changement de répertoire de stockage en cours de session : le nouveau chemin est utilisé
  pour les écritures suivantes ; le journal de l'ancien répertoire n'est pas supprimé
  implicitement.

## Critères d'acceptation

- [ ] Aller-retour sans perte : `append(generation, archive)` puis `recover_archive()` restitue
      une `SessionArchive` égale à l'archive d'origine (pixels, calques, réglages, contrôles,
      recadrage, sélection, profil).
- [ ] Format de trame : magie `IMGW`, génération `u64` LE, longueur `u32` LE, CRC32 IEEE sur
      la charge utile, charge utile = archive `.imgn` ; trame de test lisible octet par octet.
- [ ] Écriture après chaque lot édité : un lot de commandes accepté par l'acteur déclenche
      exactement une écriture WAL (génération de l'état publié) ; un lot refusé ou sans
      mutation n'écrit rien.
- [ ] Reprise : plusieurs trames valides ⇒ la dernière est renvoyée ; queue tronquée ou CRC
      invalide ⇒ la dernière trame valide précédente est reprise, sans erreur ; journal
      absent/vide ⇒ `None`.
- [ ] Journal corrompu au milieu : arrêt à la première trame invalide, queue ignorée, aucune
      trame ultérieure acceptée.
- [ ] Reset : après enregistrement explicite réussi, `reset()` vide le journal (taille 0) et
      une reprise suivante renvoie `None` ; une annulation d'enregistrement ne vide pas le
      journal.
- [ ] Configuration du stockage : `configureStorage(dir)` crée `dir/autosave/`, le WAL y est
      écrit ; erreur d'écriture répertoire en `io_error` ; aucune permission de stockage
      supplémentaire côté Android (répertoire interne / SAF).
- [ ] Préférences : `autosave` (défaut vrai) désactive réellement les écritures lorsqu'il est
      faux ; `autosaveSeconds` (15..300, pas 15, défaut 60) est persisté et respecté pour la
      consolidation.
- [ ] Erreurs typées (`io_error`, `unsupported_wal`, `corrupt_archive`) remontées sans panique
      via `DocumentJournal::record` ; une queue corrompue n'est pas une erreur bloquante.
- [ ] Limites de coût : taille max de trame 512 Mio et de journal 1 Gio respectées ;
      consolidation atomique au-delà ; coût d'écriture mesuré et documenté (une trame par lot,
      pas une trame par échantillon).
- [ ] Performance : la reprise d'un autosave 12 MP s'inscrit dans le budget d'ouverture
      ≤ 1,5 s ; l'export réel d'image 12 MP reste ≤ 800 ms et le WAL ne bloque pas le thread UI.
- [ ] Aucun libellé de marque ; aucune archive propriétaire.

## Différences assumées

- Le WAL est **notre format propre** à trames binaires (magie + génération + longueur + CRC32
  + archive `.imgn`) ; il ne reprend aucun mécanisme de la référence (pas de sidecar DOC-09,
  pas de journal propriétaire).
- Chaque trame est un **instantané complet** de l'archive `.imgn`, et non un delta : cela
  simplifie radicalement la reprise et garantit qu'une trame valide suffit à restaurer
  l'état, au prix d'un volume d'écriture plus élevé, borné par la consolidation et la taille
  max du journal. C'est un choix explicite pour M6.
- `ARCHITECTURE.md` §8.1 mentionnait un autosave « toutes les 60 s ou 50 commandes » ; le port
  `DocumentJournal` et la présente fiche précisent le comportement M6 : **écriture après
  chaque lot édité** par l'acteur, `autosaveSeconds` servant de cadence de consolidation et
  de préférence utilisateur, sans retarder l'écriture d'un lot.
- Un seul journal actif (document courant) en M6 ; le multi-documents (DOC-07, V1) et les
  versions antérieures (DOC-08, V2) ne sont pas couverts par le WAL.
- La pile d'historique undo/redo n'est pas journalisée : seule l'état documentaire complet
  l'est ; après reprise, l'historique repart d'une entrée neuve.
- Le journal n'est ni chiffré ni compressé ; il réside dans le stockage interne privé de
  l'application (Android) et est purgé après enregistrement explicite. Son contenu peut
  inclure des données de travail non enregistrées : pas de stockage externe implicite.
- Aucune promesse de récupération d'une archive dont la dernière trame est corrompue : on
  reprend la dernière trame valide antérieure, ce qui peut perdre les toutes dernières
  éditions du lot corrompu, comportement standard attendu d'un WAL.

## Adaptations Android

- Le répertoire de travail par défaut est le répertoire privé de l'application fourni par
  `getStorageDir` (`context.filesDir`), sans aucune permission de stockage ; l'action
  « Dossier de travail » des réglages configure/indique ce répertoire (`configureStorage`).
- Les écritures WAL et la consolidation s'exécutent sur le thread d'E/S de la session, jamais
  sur le thread UI ; les erreurs d'écriture sont signalées par un toast discret et non
  bloquant, sans interrompre l'édition.
- Au démarrage, l'application appelle `getStorageDir` → `configureStorage` →
  `recoverAutosave` ; si une archive valide existe, la session est restaurée et l'éditeur
  s'ouvre avec un toast « Session récupérée » ; si la queue du journal était corrompue, la
  dernière trame valide est reprise silencieusement.
- Les préférences « Sauvegarde automatique » (interrupteur) et « Intervalle de sauvegarde »
  (curseur 15..300 s, pas 15, défaut 60 s) sont exposées dans l'écran Préférences avec des
  cibles ≥ 48 dp ; désactiver l'option arrête les écritures.
- Le passage en arrière-plan (`onPause`/`onStop`) déclenche la synchronisation de la
  dernière trame en attente ; la rotation et le mode tablette ne perdent pas le journal.
- Thème sombre par défaut, libellés FR/EN localisés, aucun libellé ni ressource de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M6 | Contrats posés — implémentation et validation en cours | `core/imagin-io/src/wal.rs` (`WalJournal::new/path/append/append_bytes/recover_last/recover_archive/reset`, `DocumentJournal::record`) ; `core/imagin-app/src/ports.rs` (`DocumentJournal`, `record` documenté après chaque lot) ; `core/imagin-app/src/archive.rs` (`SessionArchive`) ; `core/imagin-app/src/session.rs` (préférences `autosave`, `autosave_seconds`) ; `ui/lib/domain/session.dart` (`configureStorage`, `recoverAutosave`) ; `ui/lib/features/settings/settings_screen.dart` (interrupteur et curseur) ; `docs/ARCHITECTURE.md` §3.2/§5/§8.1. Reste à implémenter le format binaire, le parcours de reprise, le branchement acteur/IO, le reset après sauvegarde et les tests de troncature/corruption. |
