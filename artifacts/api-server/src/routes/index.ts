import { Router, type IRouter } from "express";
import healthRouter from "./health";
import e34Router from "./e34/index";
import plannerRouter from "./planner/index";
import chatRouter from "./chat/index";
import authRouter from "./auth/index";
import { requireAuth } from "../middleware/requireAuth";

const router: IRouter = Router();

router.use(healthRouter);
router.use(authRouter);
router.use(e34Router);
router.use(plannerRouter);
router.use("/chat", requireAuth, chatRouter);

export default router;
