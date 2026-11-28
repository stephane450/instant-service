## Actualisation des données en direct

Les interfaces InstantService peuvent recevoir les changements de valeurs automatiquement, sans recharger la page.

### Pendant une interruption de connexion

Le navigateur tente de se reconnecter automatiquement. Après reconnexion, il peut récupérer les événements récents encore disponibles et resynchroniser les valeurs. Cette récupération est limitée : elle ne remplace pas l'historisation des mesures.

Une valeur affichée pendant une coupure peut être ancienne. Vérifier le rétablissement de la connexion avant de s'appuyer sur cette valeur pour une intervention.

### Surveiller les connexions

L'interface d'administration WebSocket présente les connexions actives, l'activité, la latence et les reconnexions. Le détail des clients permet de repérer une interface déconnectée ou peu active. Les actions disponibles dépendent des droits du compte, notamment `admin.manage_websocket`.

### Si les valeurs ne se mettent plus à jour

1. Vérifier que le serveur est accessible et que la session utilisateur est toujours valide.
2. Vérifier que le programme ou l'acquisition produit effectivement de nouvelles valeurs.
3. Consulter l'état des connexions dans l'administration et les diagnostics d'acquisition si un équipement est concerné.
4. Après rétablissement, vérifier les valeurs affichées. Pour consulter les mesures passées, utiliser les courbes historiques.
