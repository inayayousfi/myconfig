// Prints the number of screens and each panel as <screen>:<inayosRole>, for the displays
// scenario. It only reads.
const found = [];
panels().forEach((panel) => {
    panel.currentConfigGroup = [];
    found.push(`${panel.screen}:${panel.readConfig("inayosRole", "")}`);
});
print(`screens=${screenCount} ${found.sort().join(" ")}`);
