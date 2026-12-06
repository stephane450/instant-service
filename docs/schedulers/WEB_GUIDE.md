# Configurer un StateScheduler

## Choisir un planning

Dans la barre d’actions, cliquez sur le sélecteur pour rechercher un planning
par nom ou description. L’en-tête affiche l’heure du serveur et l’état actuel
du planning sélectionné.

## Configurer la semaine

1. Dans **États disponibles**, définissez un nom, une valeur et une couleur pour
   chaque état. Cochez **Par défaut** pour définir l’état utilisé en l’absence
   de plage applicable.
2. Sélectionnez un état, puis cliquez ou glissez sur la grille **Hebdomadaire**
   pour créer un intervalle. Le formulaire **Ajouter un intervalle** permet
   aussi de saisir le jour et les horaires.
3. Pour limiter un intervalle à certaines dates, cochez **Période spécifique**
   dans le formulaire et renseignez ses bornes.

### Saisir une plage à la seconde ou au centième

Dans **Ajouter un intervalle**, renseignez **Début** et **Fin**. Les formats
`HH:MM`, `HH:MM:SS` et `HH:MM:SS.cc` sont acceptés. Par exemple, saisissez
**08:00:15.25** et **08:00:45.50** pour activer un état au premier horaire
et le quitter exactement au second. Une saisie **08:00** correspond à
**08:00:00.00**.

La grille regroupe les plages par heure. Consultez **Intervalles configurés**
ou les infobulles pour lire leurs bornes exactes. Le pinceau agit sur des
cellules horaires et remplace les portions couvertes. Pour saisir des
bornes précises, utilisez le formulaire.

Utilisez **24:00** pour terminer à minuit. Pour une plage de 23:59:50 à
00:00:10 le lendemain, créez deux intervalles, l’un jusqu’à **24:00** et
l’autre à partir de **00:00** le jour suivant.

L’indicateur **État actuel** s’actualise toutes les 30 secondes. Une plage
courte peut donc s’appliquer entre deux affichages.

## Gérer les jours fériés

Dans l’éditeur, sélectionnez un planning qui possède un calendrier associé.
Un clic sur une date du calendrier permet d’ajouter ou de retirer une date
fixe. Le formulaire permet aussi d’ajouter une règle annuelle (le 25 décembre),
hebdomadaire (chaque dimanche) ou liée à une occurrence dans le mois (le
premier lundi de juin). Si plusieurs règles couvrent une date, elle reste
fériée tant qu’une règle s’applique. Cliquez sur **Sauvegarder** pour enregistrer
vos changements.

Le calendrier indique **quels jours** sont fériés. Dans le planning, l’onglet
**Périodes spéciales** définit **quelles plages horaires** s’appliquent ces
jours-là. Par exemple, pour une ouverture de 10 h à 12 h un lundi férié, créez
une plage spéciale le lundi de 10:00 à 12:00. En dehors de cette plage, et en
l’absence d’exception active, le planning utilise l’état par défaut.
Le formulaire des **Périodes spéciales** accepte aussi les secondes et les
centièmes.

## Exceptions horaires

### Programmer une dérogation

Une exception remplace temporairement l’état prévu par le planning de base.
Elle peut servir à programmer une fermeture, une intervention ou une
ouverture exceptionnelle.

1. Dans **Modifier les exceptions**, cliquez sur **Ajouter une exception**.
   Avec **Période datée**, renseignez les deux dates, qui sont incluses. Pour
   une seule journée, saisissez la même date dans **Du** et **Au**. Avec
   **Jours du calendrier Holidays associé**, la règle s’applique aux jours
   fériés de ce planning. Les exceptions importées peuvent aussi référencer un
   calendrier BACnet dont les dates sont conservées localement.
2. Choisissez une priorité de **1 à 16**. La priorité **1** est la plus forte.
3. Créez une transition à chaque changement d’état. La première transition
   peut commencer à **00:00** pour couvrir le début de la journée. Pour
   terminer une dérogation à une heure précise, ajoutez une transition
   **Rendre la main** à cette heure. Par exemple, une commande à
   **09:00:15.25** suivie de **Rendre la main** à **09:00:20.00** dure
   4,75 secondes. Les heures doivent être distinctes dans une même exception.
4. Cliquez sur **Enregistrer**.

### Comprendre les priorités et les transitions

Le calcul suit cet ordre :

1. La **Période de validité** du formulaire s’applique à tout le planning.
   Ses bornes sont inclusives et une borne vide laisse la période ouverte de
   ce côté. En dehors de cette période, l’état par défaut s’applique.
2. Chaque exception dont la date correspond propose l’état de sa dernière
   transition atteinte dans la journée. Avant sa première transition et après
   **Rendre la main**, elle laisse les autres règles s’appliquer. Les
   transitions recommencent chaque jour, y compris au milieu d’une période
   de plusieurs jours.
3. L’état proposé par l’exception de priorité la plus forte l’emporte. À
   priorité égale, la première exception active dans la liste est retenue.
   Utilisez **Monter** ou **Descendre** pour changer cet ordre.
4. Quand aucune exception ne propose d’état, les plages fériées s’appliquent
   les jours fériés et les plages ordinaires les autres jours. Si aucune plage
   ne couvre l’heure, l’état par défaut s’applique.

**Exemple.** Un lundi, le planning hebdomadaire prévoit **Confort** de 08:00 à
18:00. Une exception de priorité 8 impose **Réduit** de 09:00 à 16:00. Une
intervention de priorité 3 impose **Maintenance** de 11:00 à 12:00. Les deux
exceptions utilisent **Rendre la main** à leur heure de fin.

| Heure | État appliqué | Règle retenue |
|---|---|---|
| 08:00 | Confort | Les exceptions attendent leur première transition. |
| 09:00 | Réduit | La priorité 8 prend effet. |
| 11:00 | Maintenance | La priorité 3 l’emporte sur la priorité 8. |
| 12:00 | Réduit | L’intervention rend la main. La priorité 8 reste active. |
| 16:00 | Confort | La priorité 8 rend la main. La semaine reprend. |
| 18:00 | État par défaut | La plage hebdomadaire se termine à 18:00. |

## Transfert BACnet

### Lire une divergence

Une divergence compare **deux valeurs au même instant**. **Local** est l’état
calculé par StateScheduler à l’heure du relevé. **Automate** est la valeur
active lue sur l’objet Schedule BACnet (`Present_Value`). Une concordance
signifie que ces valeurs étaient égales lors de ce relevé. Deux configurations
peuvent produire la même valeur à cet instant et différer à une autre heure.

Cliquez sur **Divergences** pour filtrer le sélecteur. La liste s’actualise
toutes les 30 secondes. Ouvrez le planning concerné et dépliez **Planning
BACnet importé** pour retrouver l’heure du relevé et les deux valeurs. Un
planning lié peut afficher **BACnet** alors qu’aucun relevé n’est encore
disponible. Cherchez une ligne **Concordance au…** ou **Divergence au…** pour
savoir si une comparaison a été faite. `NULL` signifie qu’aucune valeur
d’état n’a été renvoyée de ce côté pour le relevé.

### Diagnostiquer un écart

1. **Repartez de l’heure du relevé.** Par exemple, avec « local 2 / automate
   3 » à 08:02, cherchez ce qui devait produire l’état 2 à 08:02. L’**État
   actuel** en haut de page peut avoir changé depuis.
2. **Vérifiez la règle locale applicable.** Contrôlez la période de validité,
   les dates et priorités des exceptions, les transitions **Rendre la main**,
   le calendrier des jours fériés, puis la plage horaire et l’état par défaut.
   Comparez la semaine affichée dans le détail BACnet à la semaine locale.
   Si elles concordent, vérifiez aussi les exceptions et calendriers du
   planning sur l’équipement.
3. **Comparez les horloges**, surtout si les écarts apparaissent près d’un
   changement d’état. Le bouton affiche les heures civiles du serveur et de
   l’équipement ainsi que l’écart en secondes (automate moins serveur). Si
   l’automate retarde de trois minutes, il peut encore appliquer la plage
   précédente au moment où le serveur a déjà changé d’état. Vérifiez le
   fuseau horaire et l’heure d’été avant d’interpréter l’écart comme un
   problème de synchronisation.
4. **Après correction, contrôlez un nouveau relevé.** Vérifiez son horodatage
   et comparez à nouveau les deux valeurs, idéalement autour de la transition
   qui déclenchait l’écart.

### Choisir le sens du transfert

| Configuration à conserver | Action et effet |
|---|---|
| Celle de l’automate | **Charger depuis BACnet** lit et valide la semaine, l’état par défaut, les exceptions, la période de validité et les calendriers référencés avant de les sauvegarder localement. Un échec de lecture ou de validation préserve le planning local précédent. |
| Celle de StateScheduler | **Publier le planning local vers BACnet** écrit ces éléments sur l’équipement et vérifie les propriétés modifiées par relecture. La modification d’un calendrier BACnet partagé demande une confirmation distincte. |

Les transitions hebdomadaires et les exceptions BACnet conservent leurs
secondes et leurs centièmes au chargement et à la publication. Par exemple,
deux changements d’état à **08:00:15.25** et **08:00:45.50** restent distincts.
Les plages datées et fériées du modèle local sont conservées au chargement.
Pour les publier, convertissez-les en exceptions horaires.

Si une publication s’interrompt après le début des écritures, consultez le
diagnostic pour savoir quelles propriétés ont déjà été vérifiées et
lesquelles restent incertaines. Une nouvelle publication relit l’équipement
avant de reprendre.
