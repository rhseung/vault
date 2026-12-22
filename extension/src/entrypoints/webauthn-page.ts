import { install } from "../features/passkeys/page";

export default defineUnlistedScript({
  include: ["firefox"],
  main() {
    install();
  },
});
