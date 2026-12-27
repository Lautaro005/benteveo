// Antes de pintar: si eligió un tema en esta página, ese; si no, el del sistema.
{
  const root = document.documentElement;
  root.classList.add("js-on");
  try {
    const t = localStorage.getItem("theme");
    if (t === "dark" || t === "light") root.dataset.theme = t;
  } catch {
    // Sin permiso para guardar: queda el del sistema.
  }
}
