/*
 * Vérifie une réponse fetch : si échec, délègue à /common/error-banner.js (401/403 → login,
 * autres erreurs → bandeau rouge) puis lève une exception pour stopper l'appelant.
 */
window.checkApiResponse = async function checkApiResponse(response) {
    if (!response.ok) {
        await window.handleApiError(response);
        throw new Error(`HTTP ${response.status}`);
    }
    return response;
};

window.handleApiError = async function handleApiError(response) {
    await window.InstantServiceErrorBanner.handleApiError(response);
};
