import { setupServer } from "msw/node";

/** The tests' server: it answers no call until a test says what, with orval's handlers of `#libs/api/mock`. */
export const network = setupServer();
