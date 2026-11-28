// Page de changement de mot de passe obligatoire (web/change-password.html)

function getRedirectTarget() {
    const params = new URLSearchParams(window.location.search);
    const target = params.get('redirect');
    return (target && target.startsWith('/')) ? target : '/';
}

function showError(message) {
    const el = document.getElementById('change-password-error');
    el.textContent = message;
    el.style.display = 'block';
}

document.getElementById('change-password-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    document.getElementById('change-password-error').style.display = 'none';

    const currentPassword = document.getElementById('current-password').value;
    const newPassword = document.getElementById('new-password').value;
    const confirmPassword = document.getElementById('confirm-password').value;

    if (newPassword !== confirmPassword) {
        showError('Les deux mots de passe ne correspondent pas.');
        return;
    }
    if (newPassword.length < 8) {
        showError('Le nouveau mot de passe doit contenir au moins 8 caractères.');
        return;
    }

    const submitBtn = document.getElementById('change-password-submit');
    submitBtn.disabled = true;
    try {
        const r = await fetch('/api/auth/change_password', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ current_password: currentPassword, new_password: newPassword }),
        });
        const text = await r.text();
        if (!r.ok) {
            showError(text || 'Impossible de changer le mot de passe');
            return;
        }
        window.location.href = getRedirectTarget();
    } catch {
        showError('Serveur injoignable');
    } finally {
        submitBtn.disabled = false;
    }
});
