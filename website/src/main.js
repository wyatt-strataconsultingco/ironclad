const page = document.body.dataset.page;
document.querySelectorAll("nav.links a").forEach((a) => {
  if (a.dataset.page === page) a.classList.add("active");
});

const btn = document.querySelector(".menu-btn");
const links = document.querySelector("nav.links");
btn?.addEventListener("click", () => links?.classList.toggle("open"));
