import { Router, type IRouter } from "express";
import healthRouter from "./health";
import e34Router from "./e34/index";
import plannerRouter from "./planner/index";

const router: IRouter = Router();

router.use(healthRouter);
router.use(e34Router);
router.use(plannerRouter);

export default router;
