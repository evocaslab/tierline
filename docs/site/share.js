// The share button and the heading links. Without JavaScript the button stays hidden and the links only jump.
const status = document.getElementById("share-status");
const button = document.getElementById("share");

async function copy(url) {
  try {
    await navigator.clipboard.writeText(url);
    status.textContent = "Link copied";
  } catch {
    // No clipboard (not a secure page, or refused): show the address so it can be copied by hand.
    status.textContent = `Copy this link: ${url}`;
  }
}

button.addEventListener("click", async () => {
  const url = document.querySelector('link[rel="canonical"]').href;
  if (navigator.share) {
    try {
      await navigator.share({ title: document.title, url });
      return;
    } catch (error) {
      if (error.name === "AbortError") {
        return; // the reader closed the sheet
      }
    }
  }
  await copy(url);
});
button.hidden = false;

for (const anchor of document.querySelectorAll("a.anchor")) {
  anchor.addEventListener("click", () => copy(anchor.href));
}
